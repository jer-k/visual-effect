use crate::{State, graph::Location, worker::Request};
use rune::TextEdit;
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    process::Command,
};

#[derive(Default, Copy, Clone, PartialEq, Debug)]
pub enum View {
    #[default]
    Graph,
    Features,
    Errors,
    Flow,
    Git,
    Runtime,
}

#[derive(Debug, Deserialize)]
pub struct Entry {
    pub id: Option<String>,
    pub title: String,
    pub note: String,
    pub at: Option<Location>,
}
#[derive(Debug, Deserialize)]
pub struct Section {
    pub title: String,
    pub items: Vec<Entry>,
}
pub type Sheets = HashMap<String, Vec<Section>>;
#[derive(Deserialize)]
pub struct Diff {
    pub title: String,
    pub sections: Vec<Section>,
}

pub struct Workspace {
    pub view: View,
    pub focus: Option<usize>,
    pub toggled: HashSet<String>,
    pub base: TextEdit,
    pub tip: TextEdit,
    pub busy: bool,
    pub diff: Option<Diff>,
    pub error: Option<String>,
}
impl Default for Workspace {
    fn default() -> Self {
        Self {
            view: View::Graph,
            focus: None,
            toggled: HashSet::new(),
            base: TextEdit::new("HEAD"),
            tip: TextEdit::new(""),
            busy: false,
            diff: None,
            error: None,
        }
    }
}

pub fn compare(root: &Path, base: &str, tip: &str) -> Result<Diff, String> {
    let output = Command::new("node")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("analyzer/compare.mjs"))
        .arg(root)
        .arg(base)
        .arg(tip)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .chars()
            .take(380)
            .collect());
    }
    serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())
}

impl State {
    pub fn compare(&mut self) {
        if self.desk.busy {
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        let base = self.desk.base.text.trim().to_string();
        let tip = self.desk.tip.text.trim().to_string();
        self.desk.focus = None;
        self.desk.toggled.clear();
        self.desk.busy = true;
        self.desk.diff = None;
        self.desk.error = None;
        if self.worker.is_some() {
            self.request(Request::Compare(root, base, tip, self.generation));
        } else {
            self.compared(compare(&root, &base, &tip));
        }
    }
    pub fn compared(&mut self, result: Result<Diff, String>) {
        self.desk.busy = false;
        match result {
            Ok(diff) => self.desk.diff = Some(diff),
            Err(e) => self.desk.error = Some(e),
        }
    }
    pub fn switch(&mut self, view: View) {
        use crate::graph::Kind;
        let previous = self.desk.view;
        if previous == view {
            return;
        }
        if !matches!(view, View::Graph | View::Runtime) {
            self.live.playing = false;
        }
        let context = self.inv.inspect.or(self.selected);
        self.desk.focus = None;
        self.desk.view = view;
        if matches!(previous, View::Features | View::Flow | View::Errors) {
            self.reset_search();
        }
        if view == View::Graph {
            if let Some(index) = self.inv.inspect.take()
                && previous != View::Graph
            {
                self.select(index);
            }
        } else {
            self.inv.inspect = None;
            self.inv.origin = None;
            self.inv.path = None;
            self.tree.open = false;
        }
        self.desk.toggled.clear();
        if matches!(view, View::Errors | View::Flow | View::Features) {
            self.reset_search();
            self.filter = Some(match view {
                View::Errors => Kind::Error,
                View::Flow => Kind::Endpoint,
                _ => Kind::Domain,
            });
            self.search();
            let Some(i) = context else {
                return;
            };
            let n = &self.graph.nodes[i];
            let pick = match view {
                View::Features => self.graph.index(&format!(
                    "domain:{}",
                    n.feature.as_ref().unwrap_or(&n.domain)
                )),
                View::Errors if n.kind != Kind::Error => self.graph.outgoing[i]
                    .iter()
                    .map(|&j| self.graph.links[j].to)
                    .find(|&k| self.graph.nodes[k].kind == Kind::Error),
                View::Flow if n.kind != Kind::Endpoint => self.graph.outgoing[i]
                    .iter()
                    .map(|&j| self.graph.links[j].to)
                    .chain(
                        self.graph.incoming[i]
                            .iter()
                            .map(|&j| self.graph.links[j].from),
                    )
                    .find(|k| self.results.contains(k)),
                _ => Some(i),
            };
            let next = pick
                .filter(|k| self.results.contains(k))
                .or_else(|| {
                    self.results
                        .iter()
                        .copied()
                        .find(|&j| self.graph.nodes[j].domain == n.domain)
                })
                .or_else(|| self.results.first().copied());
            if let Some(j) = next {
                self.select(j);
            }
        }
    }
}
