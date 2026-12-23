//! A bounded, expandable projection of dependency paths.
use crate::{State, graph::Graph};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct Tree {
    pub open: bool,
    pub upstream: bool,
    pub rows: Vec<Branch>,
    expanded: HashMap<String, bool>,
}

pub struct Branch {
    pub key: String,
    pub node: usize,
    pub depth: usize,
    pub via: Option<usize>,
    pub note: Option<&'static str>,
    pub toggle: Option<bool>,
}

enum Visit {
    Enter(usize, Option<usize>),
    Leave(usize),
}

impl Tree {
    pub fn rebuild(&mut self, graph: &Graph, root: Option<usize>, scope: Option<&HashSet<usize>>) {
        self.rows.clear();
        let Some(start) = root.filter(|_| self.open) else {
            return;
        };
        let mut visited = HashSet::new();
        let mut ancestors = HashSet::new();
        let mut stack = vec![Visit::Enter(start, None)];
        while let Some(item) = stack.pop() {
            let (i, via) = match item {
                Visit::Leave(i) => {
                    ancestors.remove(&i);
                    continue;
                }
                Visit::Enter(i, via) => (i, via),
            };
            let depth = ancestors.len();
            let node = &graph.nodes[i];
            let open = self.expanded.get(&node.id).copied().unwrap_or(depth < 2);
            let mut toggle = None;
            let note = if ancestors.contains(&i) {
                Some("Cycle in links")
            } else if !visited.insert(i) {
                Some("Already listed")
            } else {
                let edges = if self.upstream {
                    &graph.incoming[i]
                } else {
                    &graph.outgoing[i]
                };
                let mut children = vec![];
                let mut seen = HashSet::new();
                for &j in edges {
                    let link = &graph.links[j];
                    if !link.allowed(scope) {
                        continue;
                    }
                    let child = if self.upstream { link.from } else { link.to };
                    if seen.insert(child) {
                        children.push(Visit::Enter(child, Some(j)));
                    }
                }
                if !children.is_empty() {
                    toggle = Some(open);
                    if open {
                        ancestors.insert(i);
                        stack.push(Visit::Leave(i));
                        stack.extend(children.into_iter().rev());
                    }
                }
                None
            };
            self.rows.push(Branch {
                key: format!("branch-{i}-{via:?}"),
                node: i,
                depth,
                via,
                note,
                toggle,
            });
        }
    }
}

impl State {
    pub fn show_tree(&mut self, open: bool, upstream: bool) {
        self.tree.open = open;
        if self.tree.upstream != upstream {
            self.tree.expanded.clear();
        }
        self.tree.upstream = upstream;
        self.tree
            .rebuild(&self.graph, self.selected, self.inv.layers.as_ref());
    }

    pub fn expand(&mut self, node: usize, expanded: bool) {
        self.tree
            .expanded
            .insert(self.graph.nodes[node].id.clone(), expanded);
        self.tree
            .rebuild(&self.graph, self.selected, self.inv.layers.as_ref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_and_shared_nodes_are_different() {
        let graph: Graph = serde_json::from_value(serde_json::json!({
            "files": 1,
            "nodes": [
                { "id": "a", "name": "A", "kind": "layer" },
                { "id": "b", "name": "B", "kind": "layer" },
                { "id": "c", "name": "C", "kind": "layer" }
            ],
            "edges": [
                { "from": "a", "to": "b", "kind": "references" },
                { "from": "b", "to": "a", "kind": "references" },
                { "from": "b", "to": "c", "kind": "references" },
                { "from": "a", "to": "c", "kind": "references" }
            ]
        }))
        .unwrap();
        let mut tree = Tree {
            open: true,
            ..Default::default()
        };
        tree.rebuild(&graph, Some(0), None);
        assert_eq!(tree.rows.len(), 5);
        assert_eq!(tree.rows[2].note, Some("Cycle in links"));
        assert_eq!(tree.rows[4].note, Some("Already listed"));
        tree.expanded.insert("b".into(), false);
        tree.rebuild(&graph, Some(0), None);
        assert_eq!(tree.rows.len(), 3);
        assert_eq!(tree.rows[2].note, None);
    }
}
