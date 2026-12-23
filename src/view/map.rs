use super::*;

use rune::{LineCap, Path, Shape, canvas};

pub(super) fn panel(s: &State, index: usize, p: Paint, available: f32) -> El {
    let mut panel = col().key("map-width").grow(1.0).min_w(0.0).min_h(0.0);
    let n = &s.graph.nodes[index];
    let mut actions = row().gap(5.0).px(12.0).h(46.0).center_y();
    if !s.history.is_empty() {
        actions = actions.child(p.button("back", "‹ Back", false, |s, _| s.back()));
    }
    if let Some(start) = s.inv.origin.as_deref().and_then(|id| s.graph.index(id)) {
        panel = panel.child(actions
            .child(p.caption(format!("From  {}", s.graph.nodes[start].name)).min_w(0.0).grow(1.0).truncate_middle())
            .child(p.button("reverse", "Reverse", false, move |s, _| {
                s.trace(Some(index));
                s.select(start);
            }))
            .child(p.button("exit-trace", "End trace", true, |s, _| s.trace(None))));
    } else {
        actions = actions.child(p.button("trace", "Trace from here", false, move |s, tx| {
            s.trace(Some(index));
            tx.focus("search", true);
        }).help("Choose a second symbol to find a dependency path"));
        if n.kind != Kind::Domain {
            actions = actions.child(p.button("impact", "Impact", s.inv.impact.as_ref() == Some(&n.id),
                move |s, _| s.impact(index)).help("Find everything upstream of this symbol"));
        }
        actions = actions.child(el().grow(1.0))
            .child(p.button("tree", if s.tree.open { "Graph" } else { "Tree" }, s.tree.open,
                |s, _| s.show_tree(!s.tree.open, s.tree.upstream)));
        panel = panel.child(actions);
    }
    if let Some(entry) = s.inv.entry.as_deref().and_then(|id| s.graph.index(id)) {
        panel = panel.child(row().h(36.0).px(12.0).gap(6.0).center_y().fill(p.t.card)
            .child(p.caption(format!("Providers from {} · {} layers", s.graph.nodes[entry].name,
                s.inv.layers.as_ref().map_or(0, |l| l.len()))).truncate_middle().min_w(0.0).grow(1.0))
            .child(p.button("all-providers", "Clear", false, |s, _| s.restrict(None))));
    }
    if s.inv.origin.is_some() {
        return panel.child(trace(s, index, p));
    }
    if s.tree.open { return panel.child(tree(s, p)); }
    let width = 2.0 * MARGIN + 3.0 * CARD + 2.0 * GAP;
    let fit = ((available - 6.0) / width).clamp(0.65, 1.0);
    let zoom = fit * s.zoom;
    let mut buttons = row().gap(4.0).center_y().px(10.0).h(52.0);
    for (name, mode) in [("Links", Mode::Links), ("Dependencies", Mode::Dependencies), ("Composition", Mode::Composition)] {
        if mode != Mode::Links && !matches!(n.kind, Kind::Service | Kind::Layer | Kind::Effect | Kind::Stream) { continue; }
        if mode == Mode::Composition && matches!(n.kind, Kind::Effect | Kind::Stream) { continue; }
        let active = mode == s.mode || (mode == Mode::Links && !matches!(n.kind, Kind::Service | Kind::Layer | Kind::Effect | Kind::Stream))
            || (mode == Mode::Dependencies && s.mode == Mode::Composition && matches!(n.kind, Kind::Effect | Kind::Stream));
        buttons = buttons.child(p.button(name, name, active, move |s, _| {
            s.mode = mode;
            s.project();
        }));
    }
    buttons = buttons.child(el().grow(1.0))
        .child(p.button("zoom-out", "−", false, |s, _| s.zoom = (s.zoom - 0.1).max(0.5)))
        .child(p.button("zoom-reset", &format!("{:.0}%", zoom * 100.0), false, |s, _| s.zoom = 1.0))
        .child(p.button("zoom-in", "+", false, |s, _| s.zoom = (s.zoom + 0.1).min(1.8)));
    let headings = match (s.mode, n.kind) {
        (Mode::Dependencies, Kind::Service) => ("Required by", "Provider requirements"),
        (Mode::Composition, Kind::Service) => ("Required by", "Provided by"),
        (Mode::Composition, Kind::Layer) => ("Referenced by", "References"),
        (Mode::Dependencies, Kind::Layer) => ("Provides", "Requires"),
        (Mode::Links, _) => ("Incoming", "Outgoing"),
        (_, Kind::Effect | Kind::Stream) => ("", "Requires"),
        _ => ("Incoming", "Outgoing"),
    };
    let count = s.neighbors.left.len().max(s.neighbors.right.len()).max(1);
    let height = 106.0 + STEP * count.min(PAGE) as f32;
    let center = (height + 28.0) / 2.0;
    let mut drawing = el().size(width, height).absolute(0.0, 0.0).origin(0.0, 0.0).scale(zoom);
    for (side, (list, label)) in [
        (&s.neighbors.left, headings.0), (&s.neighbors.right, headings.1),
    ].into_iter().enumerate() {
        let x = MARGIN + (side * 2) as f32 * (CARD + GAP);
        if !label.is_empty() {
            drawing = drawing.child(p.caption(format!("{label}  ·  {}", list.len())).absolute(x, 20.0));
        }
        let start = s.pages[side] * PAGE;
        let visible = &list[start..list.len().min(start + PAGE)];
        if visible.is_empty() { continue; }
        let span = (visible.len() - 1) as f32 * STEP;
        let first = center - span / 2.0;
        let mut curves = Shape::new();
        let x0 = if side == 0 { x + CARD } else { x - GAP };
        for j in 0..visible.len() {
            let y = first + j as f32 * STEP;
            let (y1, y2) = if side == 0 { (y, center) } else { (center, y) };
            let curve = Path::new().move_to([0.0, y1])
                .cubic_to([0.52 * GAP, y1], [0.48 * GAP, y2], [GAP, y2]);
            curves = curves.stroke_path(&curve, 1.4, LineCap::Round, p.t.text_secondary);
        }
        drawing = drawing.child(canvas(curves.view_box(GAP, height)).size(GAP, height).absolute(x0, 0.0));
        for (j, &target) in visible.iter().enumerate() {
            let y = first + j as f32 * STEP;
            drawing = drawing.child(card(&s.graph.nodes[target], p, side, target).absolute(x, y - 31.0));
        }
        if list.len() > PAGE {
            let pages = list.len().div_ceil(PAGE);
            let label = format!("Page {} of {}  ›", s.pages[side] + 1, pages);
            drawing = drawing.child(p.button(&format!("page-{side}"), &label, false, move |s, _| {
                s.pages[side] = (s.pages[side] + 1) % pages;
            }).absolute(x, height - 34.0));
        }
    }
    drawing = drawing.child(card(n, p, 2, index).absolute(MARGIN + CARD + GAP, center - 31.0));
    if s.neighbors.left.is_empty() && s.neighbors.right.is_empty() {
        panel = panel.child(p.caption("No links in this view. Check Evidence for other relationships.").px(14.0).wrap());
    }
    panel.child(buttons)
        .child(col().key(format!("canvas-{}-{:?}", n.id, s.mode))
            .grow(1.0).min_h(0.0).min_w(0.0).clip_soft(0.0).scroll_xy()
            .child(el().size(width * zoom, height * zoom).child(drawing)))
}

fn card(n: &Node, p: Paint, side: usize, index: usize) -> El {
    let focus = side == 2;
    let tint = p.tint(n.kind);
    let card = col().key(format!("node-{side}-{}", n.id)).size(CARD, 62.0).radius(10.0)
        .fill(p.t.card).border(if focus { 2.0 } else { 1.0 }, if focus { tint } else { p.t.card_border })
        .px(12.0).justify_center().gap(5.0).help(format!("{}  ·  {}\n{}", n.kind.label(), n.name, n.at.as_ref().map_or("".to_owned(), |at| format!("{}:{}", at.file, at.line))))
        .child(text(format!("{}  ·  {}", n.kind.label(), n.domain)).font(type_::LABEL).color(tint).truncate())
        .child(text(&n.name).font(type_::TITLE).color(p.t.text).truncate_middle());
    if focus { card } else {
        card.role("button").label(n.name.clone()).focusable(true).hover_fill(p.t.control_track)
            .on_press(move |s: &mut State| s.select(index))
    }
}

fn trace(s: &State, index: usize, p: Paint) -> El {
    let mut list = col().key(format!("trace-{index}")).padding(18.0).gap(10.0)
        .grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false });
    let Some(path) = &s.inv.path else {
        return list.child(text("No directed path found").font(type_::TITLE).color(p.t.text))
            .child(p.caption("Try Reverse, clear the provider limit or look for an unindexed helper. Domains connect to other domains only.").wrap());
    };
    if path.is_empty() {
        return list.child(text("Choose a destination").font(type_::TITLE).color(p.t.text))
            .child(p.caption("Use the sidebar to select a second symbol. A trace follows outgoing links, including inferred matches and candidate providers.").wrap());
    }
    list = list.child(p.caption(format!("{} hops  ·  Shortest indexed path", path.len())));
    for (i, &j) in path.iter().enumerate() {
        let link = &s.graph.links[j];
        if i == 0 { list = list.child(trace_node(s, link.from, p)); }
        let mut relation = row().px(10.0).gap(6.0).center_y()
            .child(p.caption(format!("↓  {}  ·  {}", link.label, link.evidence())));
        if let Some(at) = &link.at {
            let loc = at.clone();
            relation = relation.child(p.button(&format!("hop-{i}"), &format!("Line {}", at.line), false,
                move |s, _| s.goto(&loc)).help(at.file.clone()));
        }
        list = list.child(relation).child(trace_node(s, link.to, p));
    }
    list
}

fn trace_node(s: &State, i: usize, p: Paint) -> El {
    let n = &s.graph.nodes[i];
    let label = n.at.as_ref().map_or_else(|| n.domain.clone(), |at| format!("{}:{}", at.file, at.line));
    col().key(format!("hop-node-{i}")).padding(12.0).gap(5.0).fill(p.t.card)
        .radius(9.0).border(1.0, p.tint(n.kind)).role("button").focusable(true)
        .label(n.name.clone()).hover_fill(p.t.control_track)
        .on_press(move |s: &mut State| { s.trace(None); s.select(i); })
        .child(text(format!("{}  ·  {}", n.kind.label(), n.name)).font(type_::TITLE).color(p.t.text).wrap_anywhere())
        .child(p.caption(label).truncate_head())
}

fn tree(s: &State, p: Paint) -> El {
    let upstream = s.tree.upstream;
    let header = row().h(42.0).px(12.0).gap(6.0).center_y()
        .child(p.button("down", "Dependencies", !upstream, |s, _| s.show_tree(true, false)))
        .child(p.button("up", "Consumers", upstream, |s, _| s.show_tree(true, true)))
        .child(p.caption(format!("{} rows", s.tree.rows.len())));
    let scroll = col().key(format!("tree-{:?}-{upstream}", s.selected))
        .grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false })
        .child(col().key("branches").w_full().growth(GrowthSpec::default())
            .virtual_rows(s.tree.rows.len(), 58.0,
                |s: &State, i| Cow::Borrowed(&s.tree.rows[i].key),
                move |s: &State, i| {
                    let branch = &s.tree.rows[i];
                    let index = branch.node;
                    let n = &s.graph.nodes[index];
                    let mut row = row().h(58.0).px(10.0).gap(6.0).center_y()
                        .child(el().w(15.0 * branch.depth.min(10) as f32));
                    if let Some(open) = branch.toggle {
                        row = row.child(p.button(&format!("expand-{i}"), if open { "−" } else { "+" }, false,
                            move |s, _| s.expand(index, !open)).w(28.0));
                    } else {
                        row = row.child(el().w(28.0));
                    }
                    let mut hint = branch.via.map_or_else(|| "Root".to_owned(), |j| {
                        let link = &s.graph.links[j];
                        format!("{}  {} · {}", if upstream { "←" } else { "→" }, link.label, link.evidence())
                    });
                    if let Some(note) = branch.note { hint.push_str("  ·  "); hint.push_str(note); }
                    row.child(col().min_w(0.0).grow(1.0).h(53.0).px(10.0).gap(3.0).justify_center()
                        .radius(7.0).fill(p.t.card).hover_fill(p.t.control_track)
                        .role("button").label(n.name.clone()).focusable(true)
                        .help(n.at.as_ref().map_or_else(|| n.name.clone(), |at| format!("{}:{}", at.file, at.line)))
                        .on_press(move |s: &mut State| s.select(index))
                        .child(text(format!("{}  ·  {}", n.kind.label(), n.name))
                            .font(type_::TITLE).color(p.tint(n.kind)).truncate_middle())
                        .child(p.caption(hint).truncate()))
                }));
    col().grow(1.0).min_h(0.0).child(header).child(scroll)
}
