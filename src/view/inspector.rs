use super::*;
use crate::graph::Location;

fn jump(key: String, title: String, at: &Location, p: Paint) -> El {
    let loc = at.clone();
    col()
        .key(key)
        .padding(9.0)
        .gap(5.0)
        .radius(7.0)
        .fill(p.t.bg)
        .role("button")
        .focusable(true)
        .label(title.clone())
        .hover_fill(p.t.control_track)
        .help(format!("Open {}:{}:{}", at.file, at.line, at.column))
        .on_press(move |s: &mut State| s.goto(&loc))
        .child(
            text(title)
                .font(type_::MONO_CAPTION.mono())
                .color(p.t.text)
                .wrap_anywhere(),
        )
        .child(
            p.caption(format!("{}:{}", at.file, at.line))
                .truncate_head(),
        )
}

pub(super) fn panel(s: &State, index: usize, p: Paint) -> El {
    let n = &s.graph.nodes[index];
    let mut tabs = row().gap(2.0).padding(3.).fill(p.t.bg).radius(9.);
    for (name, tab) in [
        ("Overview", Tab::Details),
        ("Steps", Tab::Steps),
        ("Evidence", Tab::Links),
    ] {
        tabs = tabs.child(
            p.button(
                &format!("tab-{name}"),
                name,
                s.inv.tab == tab,
                move |s, _| s.inv.tab = tab,
            )
            .grow(1.),
        );
    }
    let mut panel = col()
        .key(format!("inspector-{}-{:?}", n.id, s.inv.tab))
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(15.0)
        .gap(10.0)
        .child(
            row()
                .gap(6.)
                .center_y()
                .child(p.icon(n.kind, 17.))
                .child(
                    text(n.kind.label())
                        .color(p.tint(n.kind))
                        .font(type_::TITLE),
                )
                .child(p.caption(&n.domain).min_w(0.).truncate()),
        )
        .child(
            text(&n.name)
                .font(TextStyle::new(19.0, 600.0))
                .color(p.t.text)
                .wrap_anywhere()
                .selectable(true),
        );
    if let Some(detail) = &n.detail {
        panel = panel.child(p.caption(detail).wrap_anywhere().selectable(true));
    }
    if let Some(at) = &n.at {
        panel = panel.child(
            p.caption(format!("{}:{}", at.file, at.line))
                .wrap_anywhere()
                .selectable(true),
        );
    }
    panel = match s.inv.tab {
        Tab::Details => details(s, index, panel, p),
        Tab::Steps => steps(n, panel, p),
        Tab::Links => evidence(s, index, panel, p),
    };
    col()
        .w(296.0)
        .min_h(0.0)
        .fill(p.t.card)
        .child(col().padding(12.).child(tabs))
        .child(panel)
}

fn details(s: &State, index: usize, mut panel: El, p: Paint) -> El {
    let n = &s.graph.nodes[index];
    panel = panel.child(p.caption(n.kind.description()).wrap());
    if let Some(loc) = n.at.clone() {
        panel = panel.child(p.button("source", "Open in editor", true, move |s, _| s.goto(&loc)));
    }
    if s.desk.view != View::Graph {
        panel = panel.child(p.button("inspect-graph", "Show in graph", false, |s, _| {
            s.switch(View::Graph)
        }));
    }
    if n.kind == Kind::Domain || n.at.is_some() {
        let domain = n.domain.clone();
        panel = panel.child(
            p.button("browse-domain", "Browse this domain", false, move |s, _| {
                s.switch(View::Graph);
                s.reset_search();
                s.inv.domain = Some(domain.clone());
                s.search();
            }),
        );
    }
    if n.kind == Kind::Layer {
        panel = panel.child(
            p.button(
                "entry",
                "Limit providers to this layer",
                s.inv.entry.as_ref() == Some(&n.id),
                move |s, _| s.restrict(Some(index)),
            )
            .help("Follow this layer and its named layer references when choosing providers"),
        );
    }
    if n.kind == Kind::Service {
        let providers = s.graph.outgoing[index]
            .iter()
            .filter(|&&j| {
                let e = &s.graph.links[j];
                e.label == "provided by" && e.allowed(s.inv.layers.as_ref())
            })
            .count();
        panel = panel.child(
            p.caption(match providers {
                0 => "No named providers found in this scope.".to_owned(),
                1 => "One candidate provider. Inspect it in Composition.".to_owned(),
                _ => format!(
                    "{providers} candidate providers. Dependencies combines their requirements."
                ),
            })
            .wrap(),
        );
        if providers == 0 && s.inv.entry.is_some() {
            panel = panel.child(p.caption("Check the entry layer. Inline providers and runtime injections may be invisible.").wrap());
        }
    }
    if s.inv.changes.added.contains(&index) {
        panel = panel.child(p.caption("New since the comparison snapshot"));
    } else if let Some(changes) = s.inv.changes.wiring.get(&index) {
        panel = panel.child(
            p.caption(if changes.is_empty() {
                "Source or type changed since the comparison snapshot"
            } else {
                "Changed links"
            })
            .wrap(),
        );
        for change in changes {
            panel = panel.child(
                text(change)
                    .font(type_::MONO_CAPTION.mono())
                    .color(p.t.text)
                    .wrap_anywhere(),
            );
        }
    }
    for hint in &n.issues {
        panel = panel.child(
            text(hint)
                .font(type_::BODY)
                .color(p.t.text)
                .wrap_anywhere()
                .padding(10.0)
                .fill(p.t.bg)
                .border(1.0, p.tint(Kind::Endpoint))
                .radius(7.0),
        );
    }
    let query = s.query.text.trim().to_lowercase();
    if !query.is_empty() && !n.name.to_lowercase().contains(&query) && n.kind != Kind::Domain {
        for (i, step) in n
            .steps
            .iter()
            .enumerate()
            .filter(|(_, step)| {
                step.text.to_lowercase().contains(&query)
                    || step.label.to_lowercase().contains(&query)
            })
            .take(4)
        {
            panel = panel.child(jump(
                format!("match-{i}"),
                format!("{} · {}", step.label, step.text),
                &step.at,
                p,
            ));
        }
    }
    let recovery: Vec<_> = n
        .steps
        .iter()
        .filter(|step| {
            matches!(
                step.label.as_str(),
                "Handle error" | "Transform error" | "Resilience"
            )
        })
        .collect();
    if !recovery.is_empty() {
        panel = panel.child(p.caption("Failure handling"));
        if n.error.as_deref() == Some("never") {
            panel = panel.child(p.caption("No typed failure escapes here. Check whether a fallback turns an error into a value.").wrap());
        }
        for (i, step) in recovery.iter().take(3).enumerate() {
            panel = panel.child(jump(
                format!("recovery-{i}"),
                step.text.clone(),
                &step.at,
                p,
            ));
        }
        if recovery.len() > 3 {
            panel = panel.child(p.button("all-steps", "See all steps", false, |s, _| {
                s.inv.tab = Tab::Steps
            }));
        }
    }
    let labels = match n.kind {
        Kind::Layer => ["Provides", "Construction errors", "Requires"],
        Kind::Endpoint => ["Response", "Error response", "Payload or query"],
        Kind::Stream => ["Emits", "Typed errors", "Requires"],
        _ => ["Success", "Typed errors", "Requires"],
    };
    for (i, (label, value)) in labels
        .into_iter()
        .zip([&n.output, &n.error, &n.input])
        .enumerate()
    {
        if let Some(value) = value {
            let mut heading = row().center_y().child(p.caption(label));
            let mut shown = value.clone();
            if let Some((limit, _)) = value.char_indices().nth(132) {
                let expanded = s.inv.expanded_types[i];
                if !expanded {
                    shown.truncate(limit);
                    shown.push('…');
                }
                heading = heading.child(el().grow(1.)).child(
                    p.button(
                        &format!("type-{i}"),
                        if expanded { "Collapse" } else { "Full type" },
                        false,
                        move |s, _| s.inv.expanded_types[i] = !expanded,
                    )
                    .h(22.),
                );
            }
            panel = panel.child(heading).child(
                text(shown)
                    .font(type_::MONO_CAPTION.mono())
                    .color(p.t.text)
                    .wrap_anywhere()
                    .selectable(true)
                    .padding(10.0)
                    .fill(p.t.bg)
                    .radius(8.0),
            );
        }
    }
    panel
}

fn steps(n: &Node, mut panel: El, p: Paint) -> El {
    if n.steps.is_empty() {
        return panel.child(
            p.caption("No steps captured here. Follow a link in Evidence to inspect related code.")
                .wrap(),
        );
    }
    panel = panel.child(
        p.caption(if n.kind == Kind::Domain {
            "Checks and references to other domains. Select a row to open the source."
        } else {
            "In source order. Branches and recovery paths may be mutually exclusive."
        })
        .wrap(),
    );
    for (i, step) in n.steps.iter().enumerate() {
        panel = panel.child(p.caption(&step.label)).child(jump(
            format!("step-{i}"),
            step.text.clone(),
            &step.at,
            p,
        ));
    }
    if n.steps.len() >= 100 {
        panel = panel.child(p.caption("Showing the first 100 clues."));
    }
    panel
}

fn evidence(s: &State, i: usize, mut panel: El, p: Paint) -> El {
    panel = panel.child(p.caption("Type links use compiler results. Source links use declarations or syntax. Inferred matches need confirmation.").wrap());
    for (incoming, title, indices) in [
        (false, "Outgoing", &s.graph.outgoing[i]),
        (true, "Incoming", &s.graph.incoming[i]),
    ] {
        panel = panel.child(text(title).font(type_::TITLE).color(p.t.text));
        let mut count = 0;
        for &j in indices {
            let link = &s.graph.links[j];
            if !link.allowed(s.inv.layers.as_ref()) {
                continue;
            }
            let target = if incoming { link.from } else { link.to };
            let name = &s.graph.nodes[target].name;
            count += 1;
            let sentence = if incoming {
                format!("{name}  ·  {}", link.label)
            } else {
                format!("{}  →  {name}", link.label)
            };
            panel = panel.child(
                col()
                    .key(format!("edge-{incoming}-{j}"))
                    .padding(7.0)
                    .radius(6.0)
                    .focusable(true)
                    .role("button")
                    .label(sentence.clone())
                    .hover_fill(p.t.control_track)
                    .on_press(move |s: &mut State| {
                        s.switch(View::Graph);
                        s.select(target)
                    })
                    .child(
                        text(sentence)
                            .font(type_::TITLE)
                            .color(p.t.text)
                            .wrap_anywhere(),
                    ),
            );
            if let Some(at) = &link.at {
                panel = panel.child(jump(
                    format!("evidence-{incoming}-{j}"),
                    link.evidence().into(),
                    at,
                    p,
                ));
            }
        }
        if count == 0 {
            panel = panel.child(p.caption("None indexed"));
        }
    }
    panel
}
