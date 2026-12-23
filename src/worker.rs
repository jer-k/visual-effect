//! A local Node child owns compiler snapshots for just the active directory.
use crate::{State, graph::Graph};
use rune::AppHandle;
use serde::Deserialize;
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Sender},
    thread,
};

pub enum Request {
    Follow(Option<PathBuf>, u64),
    Compare(PathBuf, String, String, u64),
    Replay(u64),
    Open(PathBuf, u64),
    Source(PathBuf, usize, usize),
    Save(PathBuf, String),
}

#[derive(Deserialize)]
struct Response {
    generation: u64,
    graph: Option<Graph>,
    error: Option<String>,
    warning: Option<String>,
}

fn analyzer() -> Command {
    let mut command = Command::new("node");
    command.arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("analyzer/main.mjs"));
    command
}

/// Rune's virtual clock may finish a capture before an asynchronous scan returns.
/// Load one complete snapshot without starting watchers or updating recent folders.
pub fn snapshot(root: &Path) -> io::Result<Graph> {
    let bytes = if let Some(path) = env::var_os("VISUAL_EFFECT_SNAPSHOT") {
        fs::read(path)?
    } else {
        let output = analyzer().arg(root).output()?;
        if output.stdout.is_empty() {
            return Err(io::Error::other(
                String::from_utf8_lossy(&output.stderr).into_owned(),
            ));
        }
        output.stdout
    };
    let response: Response = serde_json::from_slice(&bytes)?;
    response.graph.ok_or_else(|| {
        io::Error::other(response.error.unwrap_or_else(|| "No graph returned".into()))
    })
}

fn preferences() -> Option<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME")?);
    Some(home.join("Library/Application Support/Visual Effect/projects.json"))
}

fn remember(path: &Path, projects: &mut Vec<PathBuf>) -> io::Result<()> {
    projects.retain(|p| p != path);
    projects.insert(0, path.to_owned());
    projects.truncate(8);
    if let Some(file) = preferences() {
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        let temp = file.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, serde_json::to_vec(projects)?)?;
        fs::rename(temp, file)?;
    }
    Ok(())
}

fn start(handle: AppHandle<State>, root: &Path, generation: u64) -> io::Result<Child> {
    let mut child = analyzer()
        .arg("--worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let output = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("Missing analyzer output"))?;
    let input = child
        .stdin
        .as_mut()
        .ok_or_else(|| io::Error::other("Missing analyzer input"))?;
    let request = serde_json::json!({ "root": root, "generation": generation });
    if let Err(error) = writeln!(input, "{request}") {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    thread::spawn(move || {
        let mut failure =
            "Analyzer stopped. Check the Node installation and npm dependencies.".to_owned();
        for line in BufReader::new(output).lines() {
            let result = line.and_then(|s| Ok(serde_json::from_str::<Response>(&s)?));
            match result {
                Ok(msg) if msg.generation == generation => {
                    handle.update(move |s, _| {
                        if s.generation != generation {
                            return;
                        }
                        s.loading = false;
                        s.notice = msg.error.or(msg.warning);
                        if let Some(graph) = msg.graph {
                            s.replace(graph);
                        }
                    });
                }
                Ok(_) => {}
                Err(error) => {
                    failure = format!("Cannot read analyzer output. {error}");
                    break;
                }
            }
        }
        handle.update(move |s, _| s.failed(generation, failure));
    });
    Ok(child)
}

fn source(path: &Path, line: usize, column: usize) -> io::Result<()> {
    let editor = env::var_os("VISUAL_EFFECT_EDITOR").unwrap_or_else(|| "code".into());
    let position = format!("{}:{line}:{column}", path.display());
    let status = match Command::new(editor).args(["--goto", &position]).status() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            Command::new("open").arg("-t").arg(path).status()?
        }
        result => result?,
    };
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("Editor failed to open file"))
    }
}

pub fn connect(handle: AppHandle<State>) -> Sender<Request> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut projects: Vec<PathBuf> = preferences()
            .and_then(|path| fs::read(path).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        projects.truncate(8);
        let initial = projects.clone();
        handle.update(move |s, _| s.projects = initial);
        let mut running: Option<Child> = None;
        let mut _follow = None;
        for request in rx {
            match request {
                Request::Follow(path, token) => {
                    _follow = path.map(|path| crate::runtime::follow(handle.clone(), path, token))
                }
                Request::Compare(root, base, tip, generation) => {
                    let ui = handle.clone();
                    thread::spawn(move || {
                        let result = crate::workspace::compare(&root, &base, &tip);
                        ui.update(move |s, _| {
                            if s.generation == generation {
                                s.compared(result)
                            }
                        });
                    });
                }
                Request::Replay(token) => {
                    let ui = handle.clone();
                    thread::spawn(move || {
                        loop {
                            thread::sleep(std::time::Duration::from_millis(650));
                            let (tx, rx) = mpsc::channel();
                            ui.update(move |s, _| {
                                if s.live.playing && token == s.live.replay {
                                    s.step_span(s.live.cursor.unwrap_or(0) + 1);
                                    if s.live.playing {
                                        let _ = tx.send(());
                                    }
                                }
                            });
                            if rx.recv_timeout(std::time::Duration::from_secs(2)).is_err() {
                                break;
                            }
                        }
                    });
                }
                Request::Open(root, generation) => {
                    if let Some(mut child) = running.take() {
                        // Closing stdin lets Node dispose its watches and compiler process.
                        drop(child.stdin.take());
                        let _ = child.wait();
                    }
                    let warning = remember(&root, &mut projects).err().map(|e| e.to_string());
                    let recent = projects.clone();
                    handle.update(move |s, _| {
                        s.projects = recent;
                        s.preference_error = warning;
                    });
                    match start(handle.clone(), &root, generation) {
                        Ok(child) => running = Some(child),
                        Err(error) => handle.update(move |s, _| {
                            s.failed(
                                generation,
                                format!("Cannot start the Node analyzer. {error}"),
                            );
                        }),
                    }
                }
                Request::Save(path, report) => {
                    if let Err(error) = fs::write(path, report) {
                        handle.update(move |s, _| {
                            s.notice = Some(format!("Could not save report. {error}"))
                        });
                    }
                }
                Request::Source(path, line, column) => {
                    let editor = handle.clone();
                    thread::spawn(move || {
                        if let Err(error) = source(&path, line, column) {
                            editor.update(move |s, _| s.notice = Some(error.to_string()));
                        }
                    });
                }
            }
        }
        if let Some(mut child) = running {
            drop(child.stdin.take());
            let _ = child.wait();
        }
    });
    tx
}
