//! Visual Effect, a local explorer for Effect v4 TypeScript projects.
#![forbid(unsafe_code)]

mod explore;
mod graph;
mod report;
mod runtime;
mod search;
mod tree;
mod view;
mod worker;
mod workspace;

use graph::{Graph, Kind, Mode, Neighbors};
use rune::{App, AppSpec, FileDialogOptions, Key, KeyEvent, TextEdit, Tx};
use std::{path::PathBuf, sync::mpsc::Sender};
use worker::Request;

struct State {
    live: runtime::Session,
    desk: workspace::Workspace,
    worker: Option<Sender<Request>>,
    projects: Vec<PathBuf>,
    recent_open: bool,
    root: Option<PathBuf>,
    generation: u64,
    loading: bool,
    notice: Option<String>,
    preference_error: Option<String>,
    graph: Graph,
    inv: explore::Investigation,
    tree: tree::Tree,
    selected: Option<usize>,
    history: Vec<String>,
    neighbors: Neighbors,
    mode: Mode,
    filter: Option<Kind>,
    query: TextEdit,
    results: Vec<usize>,
    zoom: f32,
    offsets: [usize; 2],
}

impl State {
    fn new() -> Self {
        Self {
            worker: None,
            live: Default::default(),
            desk: Default::default(),
            projects: vec![],
            recent_open: false,
            root: None,
            generation: 0,
            loading: false,
            notice: None,
            preference_error: None,
            graph: Graph::default(),
            selected: None,
            history: vec![],
            neighbors: Neighbors::default(),
            mode: Mode::Links,
            inv: explore::Investigation::default(),
            tree: tree::Tree::default(),
            filter: None,
            query: TextEdit::new(""),
            results: vec![],
            zoom: 1.0,
            offsets: [0, 0],
        }
    }

    fn pick(&mut self, tx: &mut Tx) {
        tx.open_folder(
            FileDialogOptions {
                title: "Open Effect project".into(),
                ..FileDialogOptions::default()
            },
            |state: &mut Self, result, _| match result {
                Ok(Some(path)) => state.open(path),
                Ok(None) => {}
                Err(error) => state.notice = Some(error.to_string()),
            },
        );
    }

    fn request(&mut self, request: Request) {
        if !self
            .worker
            .as_ref()
            .is_some_and(|w| w.send(request).is_ok())
        {
            self.failed(self.generation, "Project worker is unavailable.".into());
        }
    }

    fn open(&mut self, root: PathBuf) {
        self.recent_open = false;
        if self.root.as_ref() != Some(&root) {
            if self.live.file.is_some() {
                self.attach(None);
            }
            self.desk = Default::default();
            self.query.clear();
            self.filter = None;
            self.selected = None;
            self.history.clear();
            self.inv = explore::Investigation::default();
            self.tree = tree::Tree::default();
            self.mode = Mode::Links;
            self.zoom = 1.0;
            self.replace(Graph::default());
        }
        self.desk.busy = false;
        self.generation += 1;
        self.root = Some(root.clone());
        self.notice = None;
        self.loading = true;
        if self.worker.is_none() {
            self.loading = false;
            match worker::snapshot(&root) {
                Ok(graph) => self.replace(graph),
                Err(error) => self.failed(self.generation, error.to_string()),
            }
        } else {
            self.request(Request::Open(root, self.generation));
        }
    }

    fn failed(&mut self, generation: u64, message: String) {
        if self.generation == generation {
            self.loading = false;
            self.notice = Some(message);
        }
    }

    fn refresh(&mut self) {
        if !self.loading
            && let Some(root) = self.root.clone()
        {
            self.open(root);
        }
    }

    fn replace(&mut self, graph: Graph) {
        self.selected = self
            .selected
            .and_then(|i| graph.index(&self.graph.nodes[i].id))
            .or_else(|| graph.initial());
        self.inv.update(&graph);
        self.graph = graph;
        self.project();
        self.search();
    }

    fn project(&mut self) {
        self.inv.inspect = None;
        self.inv.expanded_types = [false; 3];
        self.offsets = [0, 0];
        let scope = self.inv.layers.as_ref();
        self.tree.rebuild(&self.graph, self.selected, scope);
        self.neighbors = self
            .selected
            .map(|i| self.graph.project(i, self.mode, scope))
            .unwrap_or_default();
        self.inv.path = self
            .inv
            .origin
            .as_ref()
            .and_then(|id| self.graph.index(id))
            .and_then(|start| {
                let end = self.selected?;
                if self.inv.impact.as_ref() == Some(&self.graph.nodes[end].id) {
                    self.graph.impact_path(&self.inv.impact_walk, start, end)
                } else {
                    self.graph.path(start, end, scope)
                }
            });
    }

    fn select(&mut self, index: usize) {
        self.desk.focus = None;
        self.desk.toggled.clear();
        self.inv.inspect = None;
        if let Some(i) = self.selected {
            if index == i {
                return;
            }
            if self.history.len() == 100 {
                self.history.remove(0);
            }
            self.history.push(self.graph.nodes[i].id.clone());
        }
        self.selected = Some(index);
        self.project();
    }

    fn back(&mut self) {
        if self.desk.view != workspace::View::Graph {
            self.switch(workspace::View::Graph);
            return;
        }
        while let Some(id) = self.history.pop() {
            if let Some(i) = self.graph.index(&id) {
                self.selected = Some(i);
                self.project();
                break;
            }
        }
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        match event.key {
            Key::Command('o') => self.pick(tx),
            Key::Command('f') => tx.focus("search", true),
            Key::Command('s') => self.export(tx),
            Key::Command('r') => self.refresh(),
            Key::Command('[') => self.back(),
            Key::Command('q') => tx.quit(),
            _ => return false,
        }
        true
    }
}

fn main() {
    rune::set_app_id("local.visual-effect");
    let app = App::new(AppSpec {
        on_key: Some(State::key),
        min_size: Some((1040.0, 580.0)),
        ..AppSpec::new("Visual Effect", (1440.0, 900.0), State::new, view::window)
    })
    .tab_visits_controls(true);
    let mut args = std::env::args_os().skip(1).peekable();
    let root = args
        .next_if(|arg| !arg.to_string_lossy().starts_with('-'))
        .and_then(|path| {
            std::fs::canonicalize(&path)
                .or_else(|_| std::path::absolute(path))
                .ok()
        });
    let args: Vec<_> = args.map(|arg| arg.to_string_lossy().into_owned()).collect();
    if cfg!(debug_assertions) && rune::tooling::Args::parse_from(args.clone()).headless() {
        let mut state = State::new();
        if let Some(path) = root {
            state.open(path);
        }
        app.args(args).init(move || state).run();
        return;
    }
    let worker = worker::connect(app.handle());
    app.args(args)
        .init(move || {
            let mut state = State::new();
            state.worker = Some(worker);
            if let Some(path) = root {
                state.open(path);
            }
            state
        })
        .run();
}
