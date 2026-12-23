//! Investigation state. Only stable symbol IDs survive an analyzer refresh.
use crate::{
    State,
    graph::{Baseline, Changes, Graph, Kind, Location, Walk},
    worker::Request,
};
use rune::{FileDialogOptions, Tx};
use std::collections::HashSet;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    #[default]
    Details,
    Steps,
    Links,
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum List {
    #[default]
    All,
    Checks,
    Changes,
    Impact,
}

#[derive(Default)]
pub struct Investigation {
    pub tab: Tab,
    pub list: List,
    pub choosing: bool,
    pub domain: Option<String>,
    pub entry: Option<String>,
    pub layers: Option<HashSet<usize>>,
    pub impact: Option<String>,
    pub impact_walk: Walk,
    pub include_shared: bool,
    pub origin: Option<String>,
    pub path: Option<Vec<usize>>,
    pub inspect: Option<usize>,
    pub expanded_types: [bool; 3],
    pub baseline: Option<Baseline>,
    pub changes: Changes,
}

impl Investigation {
    pub fn update(&mut self, graph: &Graph) {
        if let Some(before) = &self.baseline {
            self.changes = graph.changes(before);
        } else if !graph.nodes.is_empty() {
            self.baseline = Some(graph.baseline());
        }
        for pin in [&mut self.entry, &mut self.impact, &mut self.origin] {
            if pin.as_ref().is_some_and(|id| graph.index(id).is_none()) {
                *pin = None;
            }
        }
        if self.impact.is_none() && self.list == List::Impact {
            self.list = List::All;
        }
        if self
            .domain
            .as_ref()
            .is_some_and(|domain| !graph.nodes.iter().any(|n| &n.domain == domain))
        {
            self.domain = None;
        }
        self.scope(graph);
    }

    fn scope(&mut self, graph: &Graph) {
        self.layers = self
            .entry
            .as_ref()
            .and_then(|id| graph.index(id))
            .map(|i| graph.layer_scope(i));
        self.impact_walk = self
            .impact
            .as_ref()
            .and_then(|id| graph.index(id))
            .map(|i| graph.walk(i, true, self.include_shared, self.layers.as_ref()))
            .unwrap_or_default();
    }
}

impl State {
    pub fn search(&mut self) {
        let query = self.query.text.trim().to_lowercase();
        let inv = &self.inv;
        let initial = if query.is_empty() && inv.list == List::All {
            self.graph.initial()
        } else {
            None
        };
        let mut matches: Vec<_> = self
            .graph
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, node)| {
                if (self.desk.view == crate::workspace::View::Flow
                    && !self.graph.flows.contains_key(&node.id))
                    || self.filter.is_some_and(|kind| node.kind != kind)
                    || (node.kind == Kind::Domain && self.filter != Some(Kind::Domain))
                    || inv
                        .domain
                        .as_ref()
                        .is_some_and(|domain| &node.domain != domain)
                {
                    return None;
                }
                let include = match inv.list {
                    List::All => true,
                    List::Checks => !node.issues.is_empty(),
                    List::Changes => {
                        inv.changes.added.contains(&i) || inv.changes.modified.contains(&i)
                    }
                    List::Impact => inv.impact_walk.distance.contains_key(&i),
                };
                if !include {
                    return None;
                }
                let distance = inv
                    .impact_walk
                    .distance
                    .get(&i)
                    .copied()
                    .unwrap_or_default();
                let external = node.at.is_none() && node.kind != Kind::Domain;
                self.graph.search[i]
                    .matches(&query)
                    .or_else(|| match self.desk.view {
                        crate::workspace::View::Features
                        | crate::workspace::View::Flow
                        | crate::workspace::View::Errors => {
                            self.graph.search[i].evidence_matches(&query)
                        }
                        _ => None,
                    })
                    .map(|rank| (rank, distance, Some(i) != initial, external, i))
            })
            .collect();
        matches.sort_unstable();
        self.results = matches.into_iter().map(|(_, _, _, _, i)| i).collect();
    }

    pub fn reset_search(&mut self) {
        self.query.clear();
        self.filter = None;
        self.inv.domain = None;
        self.inv.choosing = false;
        self.inv.list = List::All;
        self.inv.impact = None;
        self.inv.impact_walk = Walk::default();
        self.search();
    }

    pub fn show_list(&mut self, list: List) {
        self.inv.choosing = false;
        self.inv.list = list;
        self.filter = None;
        if list != List::Impact {
            self.inv.impact = None;
            self.inv.impact_walk = Walk::default();
        }
        self.search();
    }

    pub fn set_kind(&mut self, kind: Option<Kind>) {
        self.filter = kind;
        self.inv.choosing = false;
        if kind == Some(Kind::Domain) {
            self.inv.domain = None;
            self.inv.list = List::All;
            self.inv.impact = None;
            self.inv.impact_walk = Walk::default();
            self.query.clear();
        }
        self.search();
    }

    pub fn impact(&mut self, i: usize) {
        self.reset_search();
        self.inv.impact = Some(self.graph.nodes[i].id.clone());
        self.inv.scope(&self.graph);
        self.show_list(List::Impact);
    }

    pub fn toggle_shared(&mut self) {
        self.inv.include_shared = !self.inv.include_shared;
        self.inv.scope(&self.graph);
        self.search();
    }

    pub fn restrict(&mut self, layer: Option<usize>) {
        self.inv.entry = layer.map(|i| self.graph.nodes[i].id.clone());
        self.inv.scope(&self.graph);
        self.project();
        self.search();
    }

    pub fn trace(&mut self, from: Option<usize>) {
        self.inv.origin = from.map(|i| self.graph.nodes[i].id.clone());
        if let Some(i) = from {
            self.reset_search();
            if self.graph.nodes[i].kind == Kind::Domain {
                self.set_kind(Some(Kind::Domain));
            }
        }
        self.project();
    }

    pub fn reset_baseline(&mut self) {
        self.inv.baseline = Some(self.graph.baseline());
        self.inv.changes = Changes::default();
        self.search();
    }

    pub fn goto(&mut self, at: &Location) {
        if let Some(root) = &self.root {
            self.request(Request::Source(root.join(&at.file), at.line, at.column));
        }
    }

    pub fn export(&mut self, tx: &mut Tx) {
        let Some(i) = self.inv.inspect.or(self.selected) else {
            return;
        };
        let report = crate::report::markdown(self, i);
        tx.save_file(
            FileDialogOptions {
                title: "Save investigation".into(),
                file_name: Some("visual-effect.md".into()),
                ..FileDialogOptions::default()
            },
            move |s: &mut State, result, _| match result {
                Ok(Some(path)) => s.request(Request::Save(path, report)),
                Ok(None) => {}
                Err(error) => s.notice = Some(error.to_string()),
            },
        );
    }
}
