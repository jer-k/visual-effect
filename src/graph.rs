//! Compiler facts and the projections used by the explorer.
use serde::Deserialize;
use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Service,
    Layer,
    Effect,
    Stream,
    Error,
    Schema,
    Endpoint,
    Handler,
    Component,
    Group,
    Tool,
    Domain,
    Helper,
}

impl Kind {
    pub const ALL: [Self; 13] = [
        Self::Service,
        Self::Layer,
        Self::Effect,
        Self::Stream,
        Self::Error,
        Self::Schema,
        Self::Endpoint,
        Self::Handler,
        Self::Component,
        Self::Group,
        Self::Tool,
        Self::Domain,
        Self::Helper,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Service => "Service",
            Self::Layer => "Layer",
            Self::Effect => "Effect",
            Self::Stream => "Stream",
            Self::Error => "Error",
            Self::Schema => "Schema",
            Self::Endpoint => "Endpoint",
            Self::Handler => "Handler",
            Self::Component => "Component",
            Self::Group => "API group",
            Self::Tool => "MCP tool",
            Self::Domain => "Domain",
            Self::Helper => "Helper",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Service => {
                "A capability requested by other code. Follow a provider to see how it is built."
            }
            Self::Layer => {
                "Constructs services. Its input shows what the caller still needs to supply."
            }
            Self::Effect => {
                "A computation or a function returning one. Its error type lists failures that can escape."
            }
            Self::Stream => {
                "A sequence of values. Its environment is needed while the stream runs."
            }
            Self::Error => {
                "Follow incoming links to see where this failure can escape or is mentioned."
            }
            Self::Schema => "Describes a data shape. Incoming links show where it is referenced.",
            Self::Endpoint => "An HTTP contract. Follow its handler toward the implementation.",
            Self::Handler => {
                "An endpoint callback. The registration layer may supply services shared with other handlers."
            }
            Self::Component => {
                "An Effect UI component. Follow its queries, child components and other references."
            }
            Self::Helper => {
                "A local function referenced by indexed code. Inspect branches and returned values here."
            }
            Self::Tool => {
                "An area-based MCP tool. Its operation is matched by group and endpoint name."
            }
            Self::Domain => {
                "Groups local symbols by feature directory or module. Links count references crossing this boundary."
            }
            Self::Group => "A named collection of HTTP endpoints.",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Location {
    pub file: String,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Deserialize)]
pub struct Step {
    pub label: String,
    pub text: String,
    pub at: Location,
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
    pub detail: Option<String>,
    revision: Option<String>,
    #[serde(default)]
    pub domain: String,
    #[serde(default)]
    pub steps: Vec<Step>,
    pub feature: Option<String>,
    #[serde(default)]
    pub clues: Vec<Step>,
    #[serde(default)]
    pub issues: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Edge {
    from: String,
    to: String,
    kind: String,
    at: Option<Location>,
}

#[derive(Debug, Deserialize)]
struct Snapshot {
    #[serde(default)]
    features: crate::workspace::Sheets,
    #[serde(default)]
    flows: crate::workspace::Sheets,
    #[serde(default)]
    failures: crate::workspace::Sheets,
    files: usize,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
}

/// All links point from a consumer toward its possible dependencies.
/// "provides" is inverted at ingestion so traces can continue into a layer.
#[derive(Debug)]
pub struct Link {
    pub from: usize,
    pub to: usize,
    pub label: String,
    pub at: Option<Location>,
}

impl Link {
    pub fn evidence(&self) -> &'static str {
        match self.label.as_str() {
            "requires" | "provided by" | "fails with" => "Type",
            "possible client" | "handled by" | "possible tool" | "catches tag" => "Inferred",
            s if s.ends_with(" link") || s.ends_with(" links") => "Grouped",
            _ => "Source",
        }
    }
}

#[derive(Default, Debug, Deserialize)]
#[serde(from = "Snapshot")]
pub struct Graph {
    pub features: crate::workspace::Sheets,
    pub flows: crate::workspace::Sheets,
    pub failures: crate::workspace::Sheets,
    pub files: usize,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    pub outgoing: Vec<Vec<usize>>,
    pub incoming: Vec<Vec<usize>>,
    ids: HashMap<String, usize>,
    span_ids: HashMap<String, Option<usize>>,
    pub search: Vec<crate::search::SearchEntry>,
    shared: HashSet<usize>,
}

impl From<Snapshot> for Graph {
    fn from(snapshot: Snapshot) -> Self {
        let count = snapshot.nodes.len();
        let mut graph = Self {
            span_ids: HashMap::new(),
            files: snapshot.files,
            features: snapshot.features,
            flows: snapshot.flows,
            failures: snapshot.failures,
            ids: snapshot
                .nodes
                .iter()
                .enumerate()
                .map(|(i, n)| (n.id.clone(), i))
                .collect(),
            search: snapshot
                .nodes
                .iter()
                .map(crate::search::SearchEntry::from)
                .collect(),
            shared: HashSet::new(),
            nodes: snapshot.nodes,
            incoming: vec![vec![]; count],
            outgoing: vec![vec![]; count],
            links: Vec::with_capacity(snapshot.edges.len()),
        };
        for (i, n) in graph
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.at.is_some())
        {
            for name in std::iter::once(&n.name).chain(
                n.clues
                    .iter()
                    .filter(|c| c.label == "Span")
                    .map(|c| &c.text),
            ) {
                graph
                    .span_ids
                    .entry(name.clone())
                    .and_modify(|v| {
                        if *v != Some(i) {
                            *v = None
                        }
                    })
                    .or_insert(Some(i));
            }
        }
        for (i, n) in graph.nodes.iter().enumerate() {
            let sections = match n.kind {
                Kind::Domain => graph.features.get(&n.domain),
                Kind::Error => graph.failures.get(&n.id),
                Kind::Endpoint => graph.flows.get(&n.id),
                _ => None,
            };
            if let Some(sections) = sections {
                graph.search[i].include_evidence(sections);
            }
        }
        for edge in snapshot.edges {
            let (Some(mut from), Some(mut to)) = (graph.index(&edge.from), graph.index(&edge.to))
            else {
                continue;
            };
            let label = if edge.kind == "provides" {
                std::mem::swap(&mut from, &mut to);
                "provided by".to_owned()
            } else {
                edge.kind
            };
            let index = graph.links.len();
            graph.outgoing[from].push(index);
            graph.incoming[to].push(index);
            graph.links.push(Link {
                from,
                to,
                label,
                at: edge.at,
            });
        }
        for (i, links) in graph.incoming.iter().enumerate() {
            if links
                .iter()
                .filter(|&&j| graph.links[j].label == "provided by")
                .nth(1)
                .is_some()
            {
                graph.shared.insert(i);
            }
        }
        graph
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Links,
    Dependencies,
    Composition,
}

#[derive(Default)]
pub struct Neighbors {
    pub left: Vec<usize>,
    pub right: Vec<usize>,
}

pub struct Previous {
    name: String,
    hash: u64,
    links: BTreeSet<String>,
}

pub type Baseline = HashMap<String, Previous>;

#[derive(Default)]
pub struct Changes {
    pub modified: HashSet<usize>,
    pub added: HashSet<usize>,
    pub removed: Vec<String>,
    pub wiring: HashMap<usize, Vec<String>>,
}

impl Graph {
    pub fn span_index(&self, name: &str) -> Option<usize> {
        self.index(name)
            .or_else(|| self.span_ids.get(name).copied().flatten())
    }

    pub fn index(&self, id: &str) -> Option<usize> {
        self.ids.get(id).copied()
    }

    pub fn initial(&self) -> Option<usize> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.kind == Kind::Endpoint && n.name.starts_with("GET "))
            .max_by_key(|(i, n)| {
                (
                    self.incoming[*i].len().min(4),
                    std::cmp::Reverse(n.name.len()),
                )
            })
            .map(|(i, _)| i)
            .or_else(|| self.nodes.iter().position(|n| n.kind == Kind::Endpoint))
            .or_else(|| {
                self.nodes
                    .iter()
                    .position(|n| n.kind == Kind::Service && n.at.is_some())
            })
            .or_else(|| self.nodes.iter().position(|n| n.kind == Kind::Layer))
            .or_else(|| (!self.nodes.is_empty()).then_some(0))
    }

    #[cfg(test)]
    pub fn neighbors(&self, index: usize, mode: Mode) -> Neighbors {
        self.project(index, mode, None)
    }

    pub fn project(&self, index: usize, mode: Mode, scope: Option<&HashSet<usize>>) -> Neighbors {
        let mut left = BTreeSet::new();
        let mut right = BTreeSet::new();
        let kind = self.nodes[index].kind;
        let all = mode == Mode::Links
            || !matches!(
                kind,
                Kind::Service | Kind::Layer | Kind::Effect | Kind::Stream
            );
        let right_label = if kind == Kind::Layer && mode == Mode::Composition {
            "references"
        } else {
            "requires"
        };
        for &j in &self.incoming[index] {
            let link = &self.links[j];
            if !link.allowed(scope) {
                continue;
            }
            if all
                || match (kind, mode) {
                    (Kind::Service, _) => link.label == "requires",
                    (Kind::Layer, Mode::Composition) => link.label == "references",
                    (Kind::Layer, _) => link.label == "provided by",
                    _ => false,
                }
            {
                left.insert(link.from);
            }
        }
        for &j in &self.outgoing[index] {
            let link = &self.links[j];
            if !link.allowed(scope) {
                continue;
            }
            if all {
                right.insert(link.to);
            } else if kind == Kind::Service && link.label == "provided by" {
                if mode == Mode::Composition {
                    right.insert(link.to);
                } else {
                    for &k in &self.outgoing[link.to] {
                        let input = &self.links[k];
                        if input.label == "requires" && input.to != index {
                            right.insert(input.to);
                        }
                    }
                }
            } else if link.label == right_label {
                right.insert(link.to);
            }
        }
        Neighbors {
            left: left.into_iter().collect(),
            right: right.into_iter().collect(),
        }
    }

    pub fn layer_scope(&self, start: usize) -> HashSet<usize> {
        let mut layers = HashSet::from([start]);
        let mut queue = vec![start];
        while let Some(i) = queue.pop() {
            for &j in &self.outgoing[i] {
                let link = &self.links[j];
                if link.label == "references" && layers.insert(link.to) {
                    queue.push(link.to);
                }
            }
        }
        layers
    }

    // Breadth-first traversal retains the exact evidence edge for each hop.
    pub fn walk(
        &self,
        start: usize,
        reverse: bool,
        include_shared: bool,
        scope: Option<&HashSet<usize>>,
    ) -> Walk {
        let mut walk = Walk {
            via: vec![None; self.nodes.len()],
            distance: HashMap::new(),
        };
        let mut queue = VecDeque::from([start]);
        while let Some(i) = queue.pop_front() {
            for &j in if reverse {
                &self.incoming[i]
            } else {
                &self.outgoing[i]
            } {
                let link = &self.links[j];
                if !link.allowed(scope) {
                    continue;
                }
                // A merged layer can re-export unrelated services. Keep it as a
                // consumer but avoid jumping back to every service in its output.
                if reverse
                    && !include_shared
                    && i != start
                    && link.label == "provided by"
                    && self.shared.contains(&i)
                {
                    continue;
                }
                let next = if reverse { link.from } else { link.to };
                if next == start || walk.via[next].is_some() {
                    continue;
                }
                walk.via[next] = Some(j);
                walk.distance
                    .insert(next, walk.distance.get(&i).copied().unwrap_or(0) + 1);
                queue.push_back(next);
            }
        }
        walk
    }

    pub fn path(
        &self,
        start: usize,
        end: usize,
        scope: Option<&HashSet<usize>>,
    ) -> Option<Vec<usize>> {
        let walk = self.walk(start, false, true, scope);
        let mut cursor = end;
        let mut result = vec![];
        while cursor != start {
            let j = walk.via[cursor]?;
            result.push(j);
            cursor = self.links[j].from;
        }
        result.reverse();
        Some(result)
    }

    /// Recover the same witnesses used to compute the displayed consumer distance.
    pub fn impact_path(&self, walk: &Walk, start: usize, root: usize) -> Option<Vec<usize>> {
        let mut cursor = start;
        let mut result = Vec::new();
        while cursor != root {
            let j = walk.via[cursor]?;
            result.push(j);
            cursor = self.links[j].to;
        }
        Some(result)
    }

    pub fn baseline(&self) -> Baseline {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.kind != Kind::Domain)
            .map(|(i, node)| {
                let mut hash = DefaultHasher::new();
                (
                    &node.revision,
                    &node.output,
                    &node.input,
                    &node.error,
                    &node.detail,
                )
                    .hash(&mut hash);
                let mut links: Vec<_> = self.outgoing[i]
                    .iter()
                    .map(|&j| {
                        let link = &self.links[j];
                        (&link.label, &self.nodes[link.to].id)
                    })
                    .collect();
                links.sort_unstable();
                links.hash(&mut hash);
                for step in &node.steps {
                    step.text.hash(&mut hash);
                }
                let labels = self.outgoing[i]
                    .iter()
                    .map(|&j| {
                        let link = &self.links[j];
                        let target = &self.nodes[link.to];
                        format!("{} · {} ({})", link.label, target.name, target.domain)
                    })
                    .collect();
                (
                    node.id.clone(),
                    Previous {
                        name: node.name.clone(),
                        hash: hash.finish(),
                        links: labels,
                    },
                )
            })
            .collect()
    }

    pub fn changes(&self, before: &Baseline) -> Changes {
        let mut delta = Changes::default();
        for (id, current) in self.baseline() {
            let i = self.ids[&id];
            match before.get(&id) {
                None => {
                    delta.added.insert(i);
                }
                Some(old) if old.hash != current.hash => {
                    delta.modified.insert(i);
                    let removed = old
                        .links
                        .difference(&current.links)
                        .map(|v| format!("− {v}"));
                    let added = current
                        .links
                        .difference(&old.links)
                        .map(|v| format!("+ {v}"));
                    delta.wiring.insert(i, removed.chain(added).collect());
                }
                _ => {}
            }
        }
        delta.removed = before
            .iter()
            .filter(|(id, _)| !self.ids.contains_key(*id))
            .map(|(_, previous)| previous.name.clone())
            .collect();
        delta.removed.sort();
        delta
    }
}

impl Link {
    pub fn allowed(&self, scope: Option<&HashSet<usize>>) -> bool {
        self.label != "provided by" || scope.is_none_or(|layers| layers.contains(&self.to))
    }
}

#[derive(Default)]
pub struct Walk {
    via: Vec<Option<usize>>,
    pub distance: HashMap<usize, usize>,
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
        }))
        .unwrap();
        let deps = graph.neighbors(0, Mode::Dependencies);
        assert_eq!(deps.left, [3]);
        assert_eq!(deps.right, [2]);
        assert_eq!(graph.neighbors(0, Mode::Composition).right, [1, 4]);
        assert_eq!(graph.neighbors(1, Mode::Composition).left, [4]);
        assert_eq!(graph.neighbors(4, Mode::Composition).right, [1]);
        assert!(graph.neighbors(4, Mode::Dependencies).right.is_empty());
    }
}

#[cfg(test)]
mod investigation_tests {
    use super::*;

    fn fixture() -> Graph {
        serde_json::from_value(serde_json::json!({
            "files": 3,
            "nodes": [
                { "id": "client", "name": "show", "kind": "effect",
                  "steps": [{ "label": "Literal", "text": "Weather unavailable",
                    "at": { "file": "card.ts", "line": 12, "column": 4 } }] },
                { "id": "route", "name": "GET /weather", "kind": "endpoint" },
                { "id": "service", "name": "Weather", "kind": "service" },
                { "id": "live", "name": "Live", "kind": "layer" },
                { "id": "demo", "name": "Demo", "kind": "layer" },
                { "id": "dep", "name": "Client", "kind": "service" },
                { "id": "entry", "name": "Main", "kind": "layer" }
            ],
            "edges": [
                { "from": "client", "to": "route", "kind": "possible client" },
                { "from": "route", "to": "service", "kind": "uses" },
                { "from": "live", "to": "service", "kind": "provides" },
                { "from": "demo", "to": "service", "kind": "provides" },
                { "from": "live", "to": "dep", "kind": "requires" },
                { "from": "dep", "to": "service", "kind": "uses" },
                { "from": "entry", "to": "demo", "kind": "references" }
            ]
        }))
        .unwrap()
    }

    #[test]
    fn traces_respect_provider_scope_and_terminate_on_cycles() {
        let graph = fixture();
        assert_eq!(graph.path(0, 5, None), Some(vec![0, 1, 2, 4]));
        assert_eq!(graph.path(0, 0, None), Some(vec![]));
        assert_eq!(graph.path(5, 0, None), None);
        let scope = graph.layer_scope(6);
        assert_eq!(scope, HashSet::from([4, 6]));
        assert!(graph.path(0, 5, Some(&scope)).is_none());
        assert_eq!(graph.project(2, Mode::Composition, Some(&scope)).right, [4]);
        assert!(graph.walk(5, true, false, None).distance.contains_key(&0));
        assert!(
            !graph
                .walk(5, true, false, Some(&scope))
                .distance
                .contains_key(&0)
        );
    }

    #[test]
    fn matches_literal_and_combined_queries_without_losing_exact_names() {
        let graph = fixture();
        assert_eq!(graph.search[0].matches("unavailable"), Some(4));
        assert!(graph.search[0].matches("effect show unavailable").is_some());
        assert_eq!(graph.search[0].matches("show missing"), None);
        assert!(graph.search[2].matches("weather") < graph.search[1].matches("weather"));
    }

    #[test]
    fn merged_outputs_are_optional_for_indirect_impact() {
        let graph: Graph = serde_json::from_value(serde_json::json!({
            "files": 1,
            "nodes": [
                {"id":"entry","name":"App","kind":"layer"},
                {"id":"weather","name":"Weather","kind":"service"},
                {"id":"store","name":"Store","kind":"service"},
                {"id":"db","name":"DB","kind":"service"}
            ],
            "edges": [
                {"from":"entry","to":"store","kind":"provides"},
                {"from":"entry","to":"weather","kind":"provides"},
                {"from":"entry","to":"db","kind":"requires"}
            ]
        }))
        .unwrap();
        let impact = graph.walk(3, true, false, None);
        assert_eq!(impact.distance.len(), 1);
        assert_eq!(graph.impact_path(&impact, 1, 3), None);
        assert_eq!(
            graph.impact_path(&graph.walk(3, true, true, None), 1, 3),
            Some(vec![1, 2])
        );
        assert_eq!(graph.walk(3, true, true, None).distance[&1], 2);
        assert_eq!(graph.walk(0, true, false, None).distance.len(), 2);
    }

    #[test]
    fn changes_ignore_position_shifts_but_include_types_and_rewiring() {
        let mut graph = fixture();
        let before = graph.baseline();
        graph.nodes[0].steps[0].at.line += 1;
        graph.nodes[1].error = Some("NotFound".into());
        graph.outgoing[2].pop();
        let delta = graph.changes(&before);
        assert_eq!(delta.modified, HashSet::from([1, 2]));
        assert_eq!(delta.wiring[&2].len(), 1);
        assert!(delta.wiring[&2][0].contains("Demo"));
        assert!(delta.added.is_empty());
        assert!(delta.removed.is_empty());
        assert_eq!(Graph::default().changes(&before).removed.len(), 7);
    }
}
