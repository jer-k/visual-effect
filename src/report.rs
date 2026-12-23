//! A portable investigation report. Keep absolute paths and snippets local.
use crate::{State, graph::Location};
use std::{collections::BTreeSet, fmt::Write};

fn position(at: Option<&Location>) -> String {
    at.map(|a| format!("{}:{}:{}", a.file, a.line, a.column))
        .unwrap_or_default()
}

fn label(text: &str) -> String {
    text.chars()
        .take(100)
        .map(|c| match c {
            c if c.is_alphanumeric() || " ._/-".contains(c) => c,
            _ => ' ',
        })
        .collect()
}

fn inline(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    format!("\x60{}\x60", text.replace(['\n', '\r', '\x60'], " "))
}

pub fn markdown(s: &State, index: usize) -> String {
    let graph = &s.graph;
    let node = &graph.nodes[index];
    let mut out = format!(
        "# Visual Effect · {}\n\n{}  {}\n\n",
        inline(&node.name),
        node.kind.label(),
        inline(&position(node.at.as_ref()))
    );
    out.push_str("Static analysis. Inferred matches and potential providers need confirmation at runtime.\n\n");
    if let Some(i) = s.inv.entry.as_deref().and_then(|id| graph.index(id)) {
        let _ = writeln!(
            out,
            "Providers limited to {} and its named layer references.\n",
            inline(&graph.nodes[i].name)
        );
    }
    for (key, value) in [
        ("Output", &node.output),
        ("Error", &node.error),
        ("Input", &node.input),
    ] {
        if let Some(v) = value {
            let _ = writeln!(out, "- {key}  {}", inline(v));
        }
    }
    for hint in &node.issues {
        let _ = writeln!(out, "- Check  {}", inline(hint));
    }
    if let Some(delta) = s.inv.changes.wiring.get(&index) {
        for change in delta {
            let _ = writeln!(out, "- Change  {}", inline(change));
        }
    }
    let links: Vec<usize> = if let Some(path) = &s.inv.path {
        out.push_str("\n## Dependency path\n\n");
        path.clone()
    } else {
        if s.inv.origin.is_some() {
            out.push_str("\nNo directed path found from the pinned symbol.\n");
        }
        out.push_str("\n## Direct links\n\n");
        graph.incoming[index]
            .iter()
            .chain(&graph.outgoing[index])
            .copied()
            .filter(|&j| graph.links[j].allowed(s.inv.layers.as_ref()))
            .collect()
    };
    let mut visible = BTreeSet::from([index]);
    for &j in &links {
        let edge = &graph.links[j];
        visible.extend([edge.from, edge.to]);
    }
    out.push_str("~~~mermaid\nflowchart LR\n");
    for i in visible {
        let n = &graph.nodes[i];
        let _ = writeln!(out, "  n{i}[\"{} · {}\"]", n.kind.label(), label(&n.name));
    }
    for &j in &links {
        let edge = &graph.links[j];
        let _ = writeln!(
            out,
            "  n{} -->|{}| n{}",
            edge.from,
            label(&edge.label),
            edge.to
        );
    }
    out.push_str("~~~\n\n");
    for j in links {
        let e = &graph.links[j];
        let _ = writeln!(
            out,
            "- {} · {} {} {}  {}",
            e.evidence(),
            inline(&graph.nodes[e.from].name),
            e.label,
            inline(&graph.nodes[e.to].name),
            inline(&position(e.at.as_ref()))
        );
    }
    if !node.steps.is_empty() {
        out.push_str("\n## Source locations\n\n");
        for step in &node.steps {
            let _ = writeln!(
                out,
                "- {}  {}",
                inline(&step.label),
                inline(&position(Some(&step.at)))
            );
        }
    }
    out
}
