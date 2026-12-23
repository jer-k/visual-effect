//! Compiler facts and the two projections used by the canvas.
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Service,
    Layer,
    Effect,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Service => "Service",
            Self::Layer => "Layer",
            Self::Effect => "Effect",
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Location {
    pub file: String,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Deserialize)]
pub struct Node {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub at: Option<Location>,
    pub output: Option<String>,
    pub error: Option<String>,
    pub input: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Relation {
    Requires,
    Provides,
    References,
}

#[derive(Debug, Deserialize)]
struct Edge {
    from: String,
    to: String,
    kind: Relation,
}

#[derive(Default, Debug, Deserialize)]
pub struct Graph {
    pub files: usize,
    pub nodes: Vec<Node>,
    edges: Vec<Edge>,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Dependencies,
    Composition,
}

#[derive(Default)]
pub struct Neighbors {
    pub left: Vec<usize>,
    pub right: Vec<usize>,
}

impl Graph {
    pub fn index(&self, id: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }

    pub fn initial(&self) -> Option<usize> {
        self.nodes.iter().position(|n| n.kind == Kind::Service && n.at.is_some())
            .or_else(|| self.nodes.iter().position(|n| n.kind == Kind::Layer))
            .or_else(|| (!self.nodes.is_empty()).then_some(0))
    }

    /// At a service, show the union of possible implementation requirements.
    /// At a recipe, keep its inputs separate from its output services.
    pub fn neighbors(&self, index: usize, mode: Mode) -> Neighbors {
        let ids: HashMap<_, _> = self.nodes.iter().enumerate()
            .map(|(i, node)| (node.id.as_str(), i)).collect();
        let selected = &self.nodes[index];
        let mut left = BTreeSet::new();
        let mut right = BTreeSet::new();
        let mut providers = BTreeSet::new();
        for edge in &self.edges {
            if edge.kind == Relation::Provides && edge.to == selected.id {
                providers.insert(edge.from.as_str());
            }
        }
        for edge in &self.edges {
            let (Some(&from), Some(&to)) = (ids.get(edge.from.as_str()), ids.get(edge.to.as_str())) else {
                continue;
            };
            match (mode, selected.kind, edge.kind) {
                (Mode::Dependencies, Kind::Service, Relation::Requires) => {
                    if to == index { left.insert(from); }
                    if providers.contains(edge.from.as_str()) && to != index { right.insert(to); }
                }
                (Mode::Dependencies, _, Relation::Provides) if from == index => { left.insert(to); }
                (Mode::Dependencies, _, Relation::Requires) if from == index => { right.insert(to); }
                (Mode::Composition, Kind::Service, Relation::Provides) if to == index => { right.insert(from); }
                (Mode::Composition, Kind::Service, Relation::Requires) if to == index => { left.insert(from); }
                (Mode::Composition, Kind::Layer, Relation::References) => {
                    if to == index { left.insert(from); }
                    if from == index { right.insert(to); }
                }
                (Mode::Composition, Kind::Effect, Relation::Requires) if from == index => { right.insert(to); }
                _ => {}
            }
        }
        Neighbors { left: left.into_iter().collect(), right: right.into_iter().collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_inputs_and_references_are_separate() {
        let graph: Graph = serde_json::from_value(serde_json::json!({
            "files": 2,
            "nodes": [
                { "id": "service", "name": "Weather", "kind": "service" },
                { "id": "recipe", "name": "Weather.layer", "kind": "layer" },
                { "id": "dep", "name": "Forecast", "kind": "service" },
                { "id": "read", "name": "read", "kind": "effect" },
                { "id": "live", "name": "live", "kind": "layer" }
            ],
            "edges": [
                { "from": "recipe", "to": "service", "kind": "provides" },
                { "from": "recipe", "to": "dep", "kind": "requires" },
                { "from": "read", "to": "service", "kind": "requires" },
                { "from": "live", "to": "recipe", "kind": "references" },
                { "from": "live", "to": "service", "kind": "provides" }
            ]
        })).unwrap();
        let deps = graph.neighbors(0, Mode::Dependencies);
        assert_eq!(deps.left, [3]);
        assert_eq!(deps.right, [2]);
        assert_eq!(graph.neighbors(0, Mode::Composition).right, [1, 4]);
        assert_eq!(graph.neighbors(1, Mode::Composition).left, [4]);
        assert_eq!(graph.neighbors(4, Mode::Composition).right, [1]);
        assert!(graph.neighbors(4, Mode::Dependencies).right.is_empty());
    }
}
