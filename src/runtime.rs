//! Local, opt-in Effect span stream. Keep only the recent tail in memory.
use crate::{State, graph::Graph, worker::Request};
use rune::{AppHandle, FileDialogOptions, Tx};
use serde::Deserialize;
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread,
    time::Duration,
};

#[derive(Debug, Deserialize, Clone)]
pub struct Span {
    #[serde(skip)]
    order: usize,
    pub trace: String,
    pub id: String,
    pub parent: Option<String>,
    pub name: String,
    pub start: u64,
    pub status: String,
    pub duration: Option<f64>,
    pub symbol: Option<String>,
    #[serde(default)]
    pub retries: usize,
}

impl Span {
    pub fn label(&self) -> String {
        let mut label = self.status.clone();
        if let Some(ms) = self.duration {
            label.push_str(&format!(" · {ms:.1} ms"));
        }
        if self.retries > 0 {
            label.push_str(&format!(
                " · {} {}",
                self.retries,
                if self.retries == 1 {
                    "retry"
                } else {
                    "retries"
                }
            ));
        }
        label
    }
    pub fn resolve(&self, g: &Graph) -> Option<usize> {
        if let Some(id) = &self.symbol {
            return g.index(id);
        }
        g.span_index(&self.name)
    }
}

#[derive(Default)]
pub struct Session {
    pub file: Option<PathBuf>,
    pub traces: Vec<Vec<Span>>,
    pub pinned: Option<String>,
    pub cursor: Option<usize>,
    pub playing: bool,
    pub replay: u64,
    pub overlay: bool,
    pub issue: Option<String>,
    pub token: u64,
}

impl Session {
    pub fn position(&self) -> usize {
        self.pinned
            .as_ref()
            .and_then(|id| self.traces.iter().position(|spans| &spans[0].trace == id))
            .unwrap_or_else(|| self.traces.len().saturating_sub(1))
    }
    pub fn current(&self) -> &[Span] {
        self.traces
            .get(self.position())
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    pub fn visible(&self) -> &[Span] {
        let spans = self.current();
        &spans[..self
            .cursor
            .map_or(spans.len(), |i| (i + 1).min(spans.len()))]
    }
    pub fn select(&mut self, pos: usize) {
        self.playing = false;
        self.cursor = None;
        self.pinned = self.traces.get(pos).map(|v| v[0].trace.clone());
    }
    pub fn replace(&mut self, result: io::Result<Vec<Vec<Span>>>) {
        match result {
            Ok(data) => {
                self.issue = data
                    .is_empty()
                    .then(|| "Waiting for complete span records. Check the JSONL format.".into());
                self.traces = data;
                if self
                    .pinned
                    .as_ref()
                    .is_some_and(|id| !self.traces.iter().any(|v| &v[0].trace == id))
                {
                    self.select(self.traces.len());
                }
            }
            Err(err) => self.issue = Some(err.to_string()),
        }
    }
}

pub fn read(path: &Path) -> io::Result<Vec<Vec<Span>>> {
    if !path.metadata()?.is_file() {
        return Err(io::Error::other("Select a JSONL file."));
    }
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    let offset = meta.len().saturating_sub(2_000_000);
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::new();
    file.take(2_000_000).read_to_end(&mut bytes)?;
    let mut grouped =
        std::collections::HashMap::<String, std::collections::HashMap<String, Span>>::new();
    for (order, line) in bytes
        .split(|b| *b == b'\n')
        .skip(usize::from(offset > 0))
        .enumerate()
    {
        if let Ok(mut s) = serde_json::from_slice::<Span>(line)
            && matches!(s.status.as_str(), "running" | "failed" | "ok")
        {
            let trace = grouped.entry(s.trace.clone()).or_default();
            s.order = trace.get(&s.id).map_or(order, |old| old.order);
            trace.insert(s.id.clone(), s);
        }
    }
    let mut traces: Vec<_> = grouped
        .into_values()
        .map(|map| {
            let mut list: Vec<_> = map.into_values().collect();
            list.sort_by_key(|s| (s.start, s.order));
            list.truncate(512);
            list
        })
        .collect();
    traces.sort_by_key(|v| (v[0].start, v[0].order));
    traces.drain(..traces.len().saturating_sub(100));
    Ok(traces)
}

pub fn follow(handle: AppHandle<State>, path: PathBuf, token: u64) -> Sender<()> {
    monitor(path, move |data| {
        handle.update(move |s, _| {
            if s.live.token == token {
                s.live.replace(data)
            }
        });
    })
}

fn monitor(
    path: PathBuf,
    mut publish: impl FnMut(io::Result<Vec<Vec<Span>>>) + Send + 'static,
) -> Sender<()> {
    let (stop, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut last = None;
        loop {
            let stamp = path.metadata().ok().map(|m| (m.len(), m.modified().ok()));
            if last != Some(stamp) {
                publish(read(&path));
                last = Some(stamp);
            }
            if !matches!(
                rx.recv_timeout(Duration::from_millis(350)),
                Err(RecvTimeoutError::Timeout)
            ) {
                break;
            }
        }
    });
    stop
}

impl State {
    pub fn attach(&mut self, path: Option<PathBuf>) {
        let token = self.live.token + 1;
        self.inv.inspect = None;
        self.live = Session {
            file: path.clone(),
            token,
            replay: self.live.replay + 1,
            overlay: path.is_some(),
            ..Default::default()
        };
        if self.worker.is_some() {
            self.request(Request::Follow(path, token))
        } else if let Some(path) = path {
            self.live.replace(read(&path))
        }
    }
    pub fn pick_spans(&mut self, tx: &mut Tx) {
        tx.open_file(
            FileDialogOptions {
                title: "Follow Effect spans".into(),
                ..Default::default()
            },
            |s: &mut Self, result, _| match result {
                Ok(Some(path)) => s.attach(Some(path)),
                Err(err) => s.live.issue = Some(err.to_string()),
                _ => {}
            },
        );
    }
    pub fn step_span(&mut self, step: usize) {
        let pos = self.live.position();
        let Some(span) = self.live.current().get(step) else {
            self.live.playing = false;
            return;
        };
        let target = span.resolve(&self.graph);
        if let Some(i) = target
            && self.desk.view == crate::workspace::View::Graph
            && self.live.overlay
        {
            self.select(i);
        } else {
            self.inv.inspect = target;
        }
        self.live.pinned = Some(self.live.traces[pos][0].trace.clone());
        self.live.cursor = Some(step);
        if step + 1 >= self.live.current().len() {
            self.live.playing = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn match_ids_and_span_literals_without_guessing_ambiguous_names() {
        let at = serde_json::json!({"file":"a.ts","line":1,"column":1});
        let graph:Graph=serde_json::from_value(serde_json::json!({
            "files":1,"edges":[],"nodes":[
            {"at":at,"id":"a","kind":"effect","name":"run","clues":[{"at":at,"label":"Span","text":"task.save"}]},
            {"at":at,"id":"b","kind":"effect","name":"run"}]
        })).unwrap();
        assert_eq!(graph.span_index("run"), None);
        assert_eq!(graph.span_index("task.save"), Some(0));
        assert_eq!(graph.span_index("b"), Some(1));
    }

    #[test]
    fn monitor_follows_real_appends_and_stops_on_disconnect() {
        use std::io::Write;
        let file = std::env::temp_dir().join(format!("ve-monitor-{}.jsonl", std::process::id()));
        let first = r#"{"trace":"r","id":"a","start":1,"name":"get","status":"running"}"#;
        let mut output = File::create(&file).unwrap();
        writeln!(output, "{first}").unwrap();
        let (tx, rx) = mpsc::channel();
        let stop = monitor(file.clone(), move |result| {
            tx.send(result.unwrap()[0][0].status.clone()).unwrap();
        });
        let wait = Duration::from_secs(3);
        assert_eq!(rx.recv_timeout(wait).unwrap(), "running");
        writeln!(output, "{}", first.replace("running", "failed")).unwrap();
        assert_eq!(rx.recv_timeout(wait).unwrap(), "failed");
        drop(stop);
        assert_eq!(rx.recv_timeout(wait), Err(RecvTimeoutError::Disconnected));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn span_updates_are_merged_and_incomplete_tail_is_ignored() {
        let file = std::env::temp_dir().join(format!("ve-spans-{}.jsonl", std::process::id()));
        let first = r#"{"trace":"r","id":"a","start":1,"name":"get","status":"running"}"#;
        let done = first.replace("running", "ok");
        std::fs::write(&file, format!("{first}\n{done}\n{{")).unwrap();
        let result = read(&file).unwrap();
        std::fs::remove_file(file).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].len(), 1);
        assert_eq!(result[0][0].status, "ok");
    }
}
