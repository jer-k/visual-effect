use super::*;

use rune::{LineCap, Path, Shape, canvas};

pub(super) fn panel(s: &State, index: usize, p: Paint, available: [f32; 2]) -> El {
    let mut panel = col()
        .fill(p.t.bg)
        .key("map-width")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0);
    let n = &s.graph.nodes[index];
    let mut actions = row().gap(5.0).px(12.0).h(48.0).center_y().fill(p.t.card);
    if !s.history.is_empty() {
        actions = actions.child(p.button("back", "‹ Back", false, |s, _| s.back()));
    }
    if let Some(start) = s.inv.origin.as_deref().and_then(|id| s.graph.index(id)) {
        panel = panel.child(
            actions
                .child(
                    p.caption(format!("From  {}", s.graph.nodes[start].name))
                        .min_w(0.0)
                        .grow(1.0)
                        .truncate_middle(),
                )
                .child(p.button("reverse", "Reverse", false, move |s, _| {
                    s.trace(Some(index));
                    s.select(start);
                }))
                .child(p.button("exit-trace", "End trace", true, |s, _| {
                    let inspected = s.inv.inspect;
                    s.trace(None);
                    if let Some(node) = inspected {
                        s.select(node);
                    }
                })),
        );
    } else {
        if let Some(root) = s.inv.impact.as_ref().and_then(|id| s.graph.index(id))
            && s.inv.impact_walk.distance.contains_key(&index)
        {
            actions = actions.child(p.button("why", "Show path", true, move |s, _| {
                s.inv.origin = Some(s.graph.nodes[index].id.clone());
                s.select(root);
            }));
        } else {
            actions = actions.child(
                p.button("trace", "Trace from here", false, move |s, tx| {
                    s.trace(Some(index));
                    tx.focus("search", true);
                })
                .help("Choose a second symbol to find a dependency path"),
            );
        }
        if n.kind != Kind::Domain {
            actions = actions.child(
                p.button(
                    "impact",
                    "Impact",
                    s.inv.impact.as_ref() == Some(&n.id),
                    move |s, _| s.impact(index),
                )
                .help("Find everything upstream of this symbol"),
            );
        }
        actions = actions.child(el().grow(1.0)).child(p.button(
            "tree",
            if s.tree.open { "Graph" } else { "Tree" },
            s.tree.open,
            |s, _| s.show_tree(!s.tree.open, s.tree.upstream),
        ));
        panel = panel.child(actions);
    }
    if let Some(entry) = s.inv.entry.as_deref().and_then(|id| s.graph.index(id)) {
        panel = panel.child(
            row()
                .h(36.0)
                .px(12.0)
                .gap(6.0)
                .center_y()
                .fill(p.t.card)
                .child(
                    p.caption(format!(
                        "Providers from {} · {} layers",
                        s.graph.nodes[entry].name,
                        s.inv.layers.as_ref().map_or(0, |l| l.len())
                    ))
                    .truncate_middle()
                    .min_w(0.0)
                    .grow(1.0),
                )
                .child(p.button("all-providers", "Clear", false, |s, _| s.restrict(None))),
        );
    }
    if s.inv.origin.is_some() {
        return panel.child(trace(s, index, p));
    }
    if s.tree.open {
        return panel.child(tree(s, p));
    }
    let [width, available_height] = available;
    let pad = if width < 600. { 12. } else { 20. };
    let gap = (width * 0.078).clamp(26., 94.);
    let card_width = ((width - 2. * (pad + gap)) / 3.).clamp(128., 245.).floor();
    let zoom = s.zoom;
    let mut buttons = row().gap(3.).center_y().px(12.).h(44.);
    let show_modes = matches!(
        n.kind,
        Kind::Service | Kind::Layer | Kind::Effect | Kind::Stream
    );
    if show_modes {
        for (name, mode) in [
            ("Links", Mode::Links),
            ("Dependencies", Mode::Dependencies),
            ("Composition", Mode::Composition),
        ] {
            let computation = matches!(n.kind, Kind::Effect | Kind::Stream);
            if mode == Mode::Composition && computation {
                continue;
            }
            let active = mode == s.mode
                || (mode == Mode::Dependencies && s.mode == Mode::Composition && computation);
            buttons = buttons.child(p.button(name, name, active, move |s, _| {
                s.mode = mode;
                s.project();
            }));
        }
    } else {
        let total = s.neighbors.left.len() + s.neighbors.right.len();
        buttons = buttons.child(
            p.caption(format!(
                "{} {}",
                total,
                if total == 1 {
                    "connection"
                } else {
                    "connections"
                }
            ))
            .px(6.),
        );
    }
    buttons = buttons
        .child(el().grow(1.0))
        .child(p.button("zoom-out", "−", false, |s, _| {
            s.zoom = (s.zoom - 0.1).max(0.5)
        }))
        .child(
            p.button(
                "zoom-reset",
                &format!("{:.0}%", zoom * 100.0),
                false,
                |s, _| s.zoom = 1.0,
            )
            .help("Fit width"),
        )
        .child(p.button("zoom-in", "+", false, |s, _| {
            s.zoom = (s.zoom + 0.1).min(1.8)
        }));
    let headings = match (s.mode, n.kind) {
        (Mode::Dependencies, Kind::Service) => ("Required by", "Provider inputs"),
        (Mode::Composition, Kind::Service) => ("Required by", "Provided by"),
        (Mode::Composition, Kind::Layer) => ("Referenced by", "References"),
        (Mode::Dependencies, Kind::Layer) => ("Provides", "Requires"),
        (Mode::Links, _) => ("Incoming", "Outgoing"),
        (_, Kind::Effect | Kind::Stream) => ("", "Requires"),
        _ => ("Incoming", "Outgoing"),
    };
    let viewport = available_height - 92. - if s.inv.entry.is_some() { 36. } else { 0. };
    let capacity = (((viewport - 72.) / 94.).floor() as usize).clamp(2, 7);
    let count = s
        .neighbors
        .left
        .len()
        .max(s.neighbors.right.len())
        .clamp(1, capacity);
    let step = ((viewport - 72.) / count as f32).clamp(94., 114.);
    let height = (viewport / zoom).max(72. + step * count as f32);
    let drawing_width = 3. * card_width + 2. * gap + 2. * pad;
    let center = height * 0.5;
    let mut drawing = el()
        .size(drawing_width, height)
        .absolute(0., 0.)
        .origin(0., 0.)
        .scale(zoom);
    let card_y = |y: f32| (y - 40.).round();
    for (side, (list, heading)) in [
        (&s.neighbors.left, headings.0),
        (&s.neighbors.right, headings.1),
    ]
    .into_iter()
    .enumerate()
    {
        if list.is_empty() {
            continue;
        }
        let x = pad + (side * 2) as f32 * (card_width + gap);
        let pages = list.len().div_ceil(capacity);
        let page = (s.offsets[side] / capacity).min(pages - 1);
        let start = page * capacity;
        let visible = &list[start..list.len().min(start + capacity)];
        let first = center - (visible.len() - 1) as f32 * step / 2.;
        let x0 = if side == 0 { x + card_width } else { x - gap };
        let mut curves = Shape::new();
        let mut heads = row()
            .gap(5.)
            .center_y()
            .w(card_width)
            .absolute(x, card_y(first) - 30.)
            .child(text(heading).font(type_::TITLE).color(p.t.text_secondary))
            .child(
                p.caption(list.len().to_string())
                    .px(5.)
                    .radius(5.)
                    .fill(p.t.control_track),
            );
        if pages > 1 {
            let pager = row()
                .center_y()
                .gap(3.)
                .child(
                    p.button(&format!("prev-{side}"), "‹", false, move |s, _| {
                        s.offsets[side] = ((page + pages - 1) % pages) * capacity;
                    })
                    .size(25., 25.)
                    .help("Previous page"),
                )
                .child(p.caption(format!("{}/{pages}", page + 1)))
                .child(
                    p.button(&format!("page-{side}"), "›", false, move |s, _| {
                        s.offsets[side] = ((page + 1) % pages) * capacity;
                    })
                    .size(25., 25.)
                    .help("Next page"),
                );
            if card_width >= 216. {
                heads = heads.child(el().grow(1.)).child(pager);
            } else {
                let bottom = first + (visible.len() - 1) as f32 * step + 45.;
                drawing = drawing.child(pager.w(card_width).center().absolute(x, bottom));
            }
        }
        drawing = drawing.child(heads);
        for (j, &target) in visible.iter().enumerate() {
            let y = first + j as f32 * step;
            let (y1, y2) = if side == 0 { (y, center) } else { (center, y) };
            let curve = Path::new().move_to([0., y1]).cubic_to(
                [0.52 * gap, y1],
                [0.48 * gap, y2],
                [gap, y2],
            );
            let tint = p.tint(s.graph.nodes[target].kind);
            let edge = p.t.bg.mix(tint, if p.dark { 0.46 } else { 0.64 });
            curves = curves.stroke_path(&curve, 1.65, LineCap::Round, edge);
            if side == 1 || j == visible.len() - 1 {
                let tip = Path::new()
                    .move_to([gap - 6., y2 - 3.5])
                    .line_to([gap - 1., y2])
                    .line_to([gap - 6., y2 + 3.5]);
                curves = curves.stroke_path(
                    &tip,
                    1.8,
                    LineCap::Round,
                    if side == 1 { edge } else { p.t.text_secondary },
                );
            }
            let (from, to) = if side == 0 {
                (target, index)
            } else {
                (index, target)
            };
            let link = s.graph.outgoing[from]
                .iter()
                .map(|&i| &s.graph.links[i])
                .find(|l| l.to == to);
            let relation = if !show_modes || s.mode == Mode::Links {
                link.map(|l| l.label.as_str()).unwrap_or("")
            } else {
                ""
            };
            drawing = drawing
                .child(card(s, p, side, target, card_width, relation).absolute(x, card_y(y)));
        }
        drawing = drawing.child(
            canvas(curves.view_box(gap, height))
                .size(gap, height)
                .absolute(x0, 0.),
        );
    }
    let focus_x = pad + card_width + gap;
    drawing = drawing.child(card(s, p, 2, index, card_width, "").absolute(focus_x, card_y(center)));
    if s.neighbors.left.is_empty() && s.neighbors.right.is_empty() {
        drawing = drawing.child(
            p.caption("No connections in this view")
                .absolute(focus_x, center + 56.),
        );
    }
    let w = (drawing_width * zoom).max(width);
    let h = (height * zoom).max(viewport);
    panel.child(buttons).child(
        col()
            .key(format!("canvas-{}-{:?}", n.id, s.mode))
            .grow(1.0)
            .min_h(0.0)
            .min_w(0.0)
            .clip_soft(0.0)
            .scroll_xy()
            .child(el().size(w, h).child(
                drawing.absolute((w - drawing_width * zoom) * 0.5, (h - height * zoom) * 0.5),
            )),
    )
}

fn card(s: &State, p: Paint, side: usize, index: usize, width: f32, relation: &str) -> El {
    let n = &s.graph.nodes[index];
    let hit = s
        .live
        .overlay
        .then(|| {
            s.live
                .visible()
                .iter()
                .rev()
                .find(|span| span.resolve(&s.graph) == Some(index))
        })
        .flatten();
    let focus = side == 2 || hit.is_some();
    let tint = hit.map_or(p.tint(n.kind), |span| {
        if span.status == "failed" {
            p.tint(Kind::Error)
        } else {
            p.tint(Kind::Stream)
        }
    });
    let surface = if focus {
        p.t.card.mix(tint, if p.dark { 0.09 } else { 0.06 })
    } else {
        p.t.card
    };
    let detail = if let Some(span) = hit {
        span.label()
    } else if !relation.is_empty() {
        relation.to_owned()
    } else if let Some(at) = &n.at {
        format!(
            "{}:{}",
            at.file.rsplit('/').next().unwrap_or(&at.file),
            at.line
        )
    } else {
        n.detail.clone().unwrap_or_else(|| "External type".into())
    };
    let title = if width < 175. {
        match n.kind {
            Kind::Handler => n.name.rsplit('.').next().unwrap_or(&n.name),
            Kind::Layer => n.name.strip_suffix(".layer").unwrap_or(&n.name),
            Kind::Service
                if let Some((module, name)) = n.name.split_once('.')
                    && name == module =>
            {
                name
            }
            _ => &n.name,
        }
    } else {
        &n.name
    };
    let mut heading = row()
        .gap(5.)
        .center_y()
        .child(p.icon(n.kind, 15.))
        .child(text(n.kind.label()).font(type_::LABEL).color(tint));
    if width > 168. && n.kind != Kind::Domain {
        heading = heading
            .child(el().grow(1.))
            .child(p.caption(&n.domain).min_w(0.).truncate());
    }
    let card = col()
        .key(format!("node-{side}-{}", n.id))
        .size(width, 80.)
        .radius(11.)
        .fill(surface)
        .border(
            if focus { 1.7 } else { 1. },
            if focus { tint } else { p.t.card_border },
        )
        .shadow(
            2.,
            6.,
            p.t.shadow_soft.alpha(if p.dark { 0.19 } else { 0.055 }),
        )
        .px(if width < 160. { 9. } else { 12. })
        .justify_center()
        .gap(5.)
        .help(format!(
            "{} · {}\n{}",
            n.kind.label(),
            n.name,
            n.at.as_ref()
                .map_or_else(|| n.domain.clone(), |at| format!("{}:{}", at.file, at.line))
        ))
        .child(heading)
        .child(
            text(title)
                .font(TextStyle::new(if width < 160. { 13. } else { 14. }, 620.))
                .color(p.t.text)
                .truncate_middle(),
        )
        .child(p.caption(detail).truncate_middle());
    if side == 2 {
        card
    } else {
        card.role("button")
            .label(n.name.clone())
            .focusable(true)
            .hover_fill(p.selected())
            .press_fill(p.t.control_off)
            .on_press(move |s: &mut State| s.select(index))
    }
}

fn trace(s: &State, index: usize, p: Paint) -> El {
    let mut list = col()
        .key(format!("trace-{index}"))
        .padding(16.0)
        .gap(3.0)
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    let Some(path) = &s.inv.path else {
        return list.child(text("No directed path found").font(type_::TITLE).color(p.t.text))
            .child(p.caption("Try Reverse, clear the provider limit or look for an unindexed helper. Domains connect to other domains only.").wrap());
    };
    if path.is_empty() {
        return list.child(text("Choose a destination").font(type_::TITLE).color(p.t.text))
            .child(p.caption("Use the sidebar to select a second symbol. A trace follows outgoing links, including inferred matches and candidate providers.").wrap());
    }
    let inferred = path
        .iter()
        .filter(|&&j| s.graph.links[j].evidence() == "Inferred")
        .count();
    list = list.child(
        row()
            .center_y()
            .h(28.)
            .child(
                text(format!(
                    "{} {}  ·  Shortest path",
                    path.len(),
                    if path.len() == 1 { "hop" } else { "hops" }
                ))
                .font(type_::TITLE)
                .color(p.t.text),
            )
            .child(el().grow(1.))
            .child(p.caption(format!("{inferred} inferred"))),
    );
    for (i, &j) in path.iter().enumerate() {
        let link = &s.graph.links[j];
        if i == 0 {
            list = list.child(trace_node(s, link.from, p));
        }
        let mut relation = row()
            .px(13.)
            .h(26.)
            .gap(7.)
            .center_y()
            .child(p.caption(format!("↓   {}", link.label)))
            .child(
                text(link.evidence())
                    .font(type_::LABEL)
                    .color(if link.evidence() == "Inferred" {
                        p.tint(Kind::Endpoint)
                    } else {
                        p.t.text_secondary
                    })
                    .px(6.)
                    .radius(4.)
                    .fill(p.t.control_track),
            );
        if let Some(at) = &link.at {
            let loc = at.clone();
            relation = relation.child(el().grow(1.)).child(
                p.button(
                    &format!("hop-{i}"),
                    &format!("Line {} ↗", loc.line),
                    false,
                    move |s, _| s.goto(&loc),
                )
                .h(24.)
                .help(at.file.clone()),
            );
        }
        list = list.child(relation).child(trace_node(s, link.to, p));
    }
    list
}

fn trace_node(s: &State, i: usize, p: Paint) -> El {
    let n = &s.graph.nodes[i];
    let label =
        n.at.as_ref()
            .map_or_else(|| n.domain.clone(), |at| format!("{}:{}", at.file, at.line));
    let active = s.inv.inspect.or(s.selected) == Some(i);
    row()
        .key(format!("hop-node-{i}"))
        .h(48.)
        .px(12.)
        .gap(10.)
        .center_y()
        .fill(if active { p.selected() } else { p.t.card })
        .radius(9.)
        .border(
            1.,
            if active {
                p.tint(n.kind)
            } else {
                p.t.card_border
            },
        )
        .role("button")
        .focusable(true)
        .label(n.name.clone())
        .hover_fill(p.t.control_track)
        .on_press(move |s: &mut State| {
            s.inv.inspect = Some(i);
            s.inv.expanded_types = [false; 3];
        })
        .child(p.icon(n.kind, 18.))
        .child(
            col()
                .gap(2.)
                .min_w(0.)
                .grow(1.)
                .child(
                    text(&n.name)
                        .font(type_::TITLE)
                        .color(p.t.text)
                        .truncate_middle(),
                )
                .child(p.caption(label).truncate_head()),
        )
        .child(
            text(n.kind.label())
                .font(type_::LABEL)
                .color(p.tint(n.kind)),
        )
}

fn tree(s: &State, p: Paint) -> El {
    let upstream = s.tree.upstream;
    let header = row()
        .h(42.0)
        .px(12.0)
        .gap(6.0)
        .center_y()
        .child(p.button("down", "Dependencies", !upstream, |s, _| {
            s.show_tree(true, false)
        }))
        .child(p.button("up", "Consumers", upstream, |s, _| s.show_tree(true, true)))
        .child(p.caption(format!("{} rows", s.tree.rows.len())));
    let scroll = col()
        .key(format!("tree-{:?}-{upstream}", s.selected))
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            col()
                .key("branches")
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows(
                    s.tree.rows.len(),
                    58.0,
                    |s: &State, i| Cow::Borrowed(&s.tree.rows[i].key),
                    move |s: &State, i| {
                        let branch = &s.tree.rows[i];
                        let index = branch.node;
                        let n = &s.graph.nodes[index];
                        let mut row = row()
                            .h(58.0)
                            .px(10.0)
                            .gap(6.0)
                            .center_y()
                            .child(el().w(15.0 * branch.depth.min(10) as f32));
                        if let Some(open) = branch.toggle {
                            row = row.child(
                                p.button(
                                    &format!("expand-{i}"),
                                    if open { "⌄" } else { "›" },
                                    false,
                                    move |s, _| s.expand(index, !open),
                                )
                                .w(28.0),
                            );
                        } else {
                            row = row.child(el().w(28.0));
                        }
                        let mut hint = branch.via.map_or_else(
                            || "Root".to_owned(),
                            |j| {
                                let link = &s.graph.links[j];
                                format!(
                                    "{}  {} · {}",
                                    if upstream { "←" } else { "→" },
                                    link.label,
                                    link.evidence()
                                )
                            },
                        );
                        if let Some(note) = branch.note {
                            hint.push_str("  ·  ");
                            hint.push_str(note);
                        }
                        row.child(
                            col()
                                .min_w(0.0)
                                .grow(1.0)
                                .h(53.0)
                                .px(10.0)
                                .gap(3.0)
                                .justify_center()
                                .radius(7.0)
                                .fill(p.t.card)
                                .hover_fill(p.t.control_track)
                                .role("button")
                                .label(n.name.clone())
                                .focusable(true)
                                .help(n.at.as_ref().map_or_else(
                                    || n.name.clone(),
                                    |at| format!("{}:{}", at.file, at.line),
                                ))
                                .on_press(move |s: &mut State| s.select(index))
                                .child(
                                    rune::row()
                                        .gap(6.)
                                        .center_y()
                                        .child(p.icon(n.kind, 16.))
                                        .child(
                                            text(&n.name)
                                                .font(type_::TITLE)
                                                .color(p.t.text)
                                                .min_w(0.)
                                                .truncate_middle(),
                                        )
                                        .child(el().grow(1.))
                                        .child(p.caption(&n.domain).truncate()),
                                )
                                .child(p.caption(hint).truncate()),
                        )
                    },
                ),
        );
    col().grow(1.0).min_h(0.0).child(header).child(scroll)
}
