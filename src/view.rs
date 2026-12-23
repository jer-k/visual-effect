//! Native project browser, focused graph and type inspector.
use crate::{State, graph::{Kind, Mode, Node}};
use rune::{
    Color, Cx, El, GrowthSpec, ScrollSpec, TextStyle, Tx, col, el, row, text, text_input,
    tok::{self, Theme, type_},
};
use std::borrow::Cow;

const ROW: f32 = 49.0;
const CARD: f32 = 184.0;
const STEP: f32 = 80.0;
const GAP: f32 = 48.0;
const MARGIN: f32 = 22.0;
const PAGE: usize = 7;

#[derive(Clone, Copy)]
struct Paint {
    t: Theme,
    dark: bool,
}

impl Paint {
    fn tint(self, kind: Kind) -> Color {
        tok::accent(match kind { Kind::Service => 0, Kind::Layer => 1, Kind::Effect => 4 }, self.dark)
    }

    fn caption(self, value: impl Into<String>) -> El {
        text(value).font(type_::LABEL).color(self.t.text_secondary)
    }

    fn button(self, key: &str, label: &str, active: bool, action: impl Fn(&mut State, &mut Tx) + 'static) -> El {
        row().key(key).role("button").label(label).focusable(true)
            .h(30.0).px(8.0).center().radius(7.0)
            .fill(if active { self.t.control_off } else { self.t.card })
            .hover_fill(self.t.control_track).on_press(action)
            .child(text(label).font(type_::TITLE).color(if active { self.t.text } else { self.t.text_secondary }))
    }
}

pub fn window(s: &State, cx: &mut Cx<State>) -> El {
    let dark = cx.system_dark();
    let p = Paint { t: tok::theme(dark), dark };
    let mut toolbar = row().h(58.0).px(16.0).gap(10.0).center_y().fill(p.t.card)
        .child(text("Visual Effect").font(TextStyle::new(16.0, 650.0)).color(p.t.text))
        .child(p.button("open", "Open folder…", false, State::pick).help("Open project  ⌘O"));
    if let Some(root) = &s.root {
        toolbar = toolbar.child(p.caption(root.display().to_string()).min_w(0.0).grow(1.0).truncate_middle())
            .child(p.caption(if s.loading { "Indexing…".into() } else {
                format!("{} files  ·  {} symbols", s.graph.files, s.graph.nodes.len())
            }))
            .child(p.button("refresh", "Refresh", false, |s, _| s.refresh()));
    }
    let mut window = col().w_full().h_full().fill(p.t.bg).child(toolbar);
    for notice in [&s.notice, &s.preference_error].into_iter().flatten() {
        window = window.child(text(notice).font(type_::BODY).color(p.t.text)
            .padding(12.0).wrap_anywhere().fill(p.t.control_off));
    }
    let mut body = row().grow(1.0).min_h(0.0).gap(1.0).child(sidebar(s, p));
    if let Some(i) = s.selected {
        body = body.child(canvas(s, i, p)).child(inspector(&s.graph.nodes[i], p));
    } else {
        let title = if s.loading { "Reading TypeScript projects…" }
            else if s.root.is_none() { "Explore an Effect project" }
            else if s.notice.is_some() { "Couldn’t index this folder" }
            else { "No Effect symbols found" };
        body = body.child(col().min_w(0.0).grow(1.0).center().gap(14.0)
            .child(text(title).font(TextStyle::new(23.0, 600.0)).color(p.t.text))
            .child(p.caption("Choose a folder with a tsconfig.json and installed Effect v4 dependencies."))
            .child(p.button("choose", "Open folder…", true, State::pick)));
    }
    window.child(body)
}

fn sidebar(s: &State, p: Paint) -> El {
    let mut bar = col().w(252.0).min_h(0.0).padding(12.0).gap(8.0).fill(p.t.card);
    if !s.projects.is_empty() {
        let mut recent = col().key("recent").h((s.projects.len().min(3) * 32) as f32)
            .scroll(ScrollSpec { stick_bottom: false });
        for (i, root) in s.projects.iter().enumerate() {
            let path = root.clone();
            let name = root.file_name().unwrap_or(root.as_os_str()).to_string_lossy();
            let active = s.root.as_ref() == Some(root);
            recent = recent.child(row().key(format!("project-{i}")).h(32.0).center_y()
                .px(8.0).radius(6.0).focusable(true).role("button").label(name.to_string())
                .help(root.display().to_string()).hover_fill(p.t.control_track)
                .on_press(move |s: &mut State| s.open(path.clone()))
                .child(text(name.to_string()).font(type_::TITLE).truncate()
                    .color(if active { p.tint(Kind::Service) } else { p.t.text })));
        }
        bar = bar.child(p.caption("Recent projects")).child(recent);
    }
    let mut filters = row().gap(2.0);
    for (name, kind) in [("All", None), ("Service", Some(Kind::Service)),
                         ("Layer", Some(Kind::Layer)), ("Effect", Some(Kind::Effect))] {
        filters = filters.child(p.button(&format!("filter-{name}"), name, s.filter == kind, move |s, _| {
            s.filter = kind;
            s.search();
        }));
    }
    bar = bar.child(row().h(36.0).px(9.0).radius(8.0).center_y().fill(p.t.bg)
        .border(1.0, p.t.card_border).child(text_input(&s.query, type_::BODY).key("search")
            .label("Search symbols and files").placeholder("Search symbols or files", p.t.text_secondary)
            .color(p.t.text).grow(1.0).min_w(0.0)
            .on_edit(|s: &mut State| &mut s.query)
            .on_input_change(|s: &mut State, _| s.search())))
        .child(filters).child(p.caption(format!("{} results", s.results.len())));
    bar.child(col().key("results").grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false })
        .child(col().key("symbols").w_full().growth(GrowthSpec::default())
            .virtual_rows(s.results.len(), ROW,
                |s: &State, i| Cow::Borrowed(&s.graph.nodes[s.results[i]].id),
                move |s: &State, i| {
                    let index = s.results[i];
                    let node = &s.graph.nodes[index];
                    let path = node.at.as_ref().map_or("External type", |at| at.file.as_str());
                    row().h(ROW).px(7.0).center_y().gap(9.0).radius(7.0)
                        .role("button").label(node.name.clone()).focusable(true)
                        .fill(if s.selected == Some(index) { p.t.control_off } else { p.t.card })
                        .hover_fill(p.t.control_track).on_press(move |s: &mut State| s.select(index))
                        .child(el().size(7.0, 7.0).radius(3.5).fill(p.tint(node.kind)))
                        .child(col().min_w(0.0).grow(1.0).gap(3.0)
                            .child(text(&node.name).font(type_::TITLE).color(p.t.text).truncate())
                            .child(p.caption(path).truncate_head()))
                })))
}

fn inspector(n: &Node, p: Paint) -> El {
    let mut panel = col().key(format!("inspector-{}", n.id)).w(272.0).min_h(0.0)
        .fill(p.t.card).scroll(ScrollSpec { stick_bottom: false }).padding(18.0).gap(12.0)
        .child(text(n.kind.label()).color(p.tint(n.kind)).font(type_::TITLE))
        .child(text(&n.name).font(TextStyle::new(19.0, 600.0)).color(p.t.text).wrap_anywhere());
    if let Some(at) = &n.at {
        panel = panel.child(p.caption(format!("{}:{}", at.file, at.line)).wrap_anywhere())
            .child(p.button("source", "Open in editor", true, |s, _| s.source()));
    } else {
        panel = panel.child(p.caption("No local declaration available.").wrap());
    }
    let layer = n.kind == Kind::Layer;
    for (label, value) in [
        (if layer { "Provides" } else { "Success" }, &n.output),
        (if layer { "Construction errors" } else { "Typed errors" }, &n.error),
        ("Requires", &n.input),
    ] {
        if let Some(value) = value {
            panel = panel.child(p.caption(label))
                .child(text(value).font(type_::MONO_CAPTION).color(p.t.text).wrap_anywhere()
                    .padding(10.0).fill(p.t.bg).radius(8.0));
        }
    }
    if n.kind == Kind::Service {
        panel = panel.child(p.caption("Dependencies combine the requirements of all known providers. Select a layer in Composition to inspect a specific recipe.").wrap());
    }
    panel
}

fn canvas(s: &State, index: usize, p: Paint) -> El {
    let mut buttons = row().gap(4.0).center_y().px(10.0).h(52.0);
    if !s.history.is_empty() { buttons = buttons.child(p.button("back", "Back", false, |s, _| s.back())); }
    for (name, mode) in [("Dependencies", Mode::Dependencies), ("Composition", Mode::Composition)] {
        buttons = buttons.child(p.button(name, name, s.mode == mode, move |s, _| {
            s.mode = mode;
            s.project();
        }));
    }
    buttons = buttons.child(el().grow(1.0))
        .child(p.button("zoom-out", "−", false, |s, _| s.zoom = (s.zoom - 0.1).max(0.5)))
        .child(p.button("zoom-reset", &format!("{:.0}%", s.zoom * 100.0), false, |s, _| s.zoom = 1.0))
        .child(p.button("zoom-in", "+", false, |s, _| s.zoom = (s.zoom + 0.1).min(1.8)));
    let n = &s.graph.nodes[index];
    let headings = match (s.mode, n.kind) {
        (Mode::Dependencies, Kind::Service) => ("Required by", "Provider requirements"),
        (Mode::Composition, Kind::Service) => ("Required by", "Provided by"),
        (Mode::Composition, Kind::Layer) => ("Referenced by", "References"),
        (_, Kind::Effect) => ("", "Requires"),
        _ => ("Provides", "Requires"),
    };
    let count = s.neighbors.left.len().max(s.neighbors.right.len()).max(1);
    let width = 2.0 * MARGIN + 3.0 * CARD + 2.0 * GAP;
    let height = 106.0 + STEP * count.min(PAGE) as f32;
    let center = (height + 28.0) / 2.0;
    let mut drawing = el().size(width, height).absolute(0.0, 0.0).origin(0.0, 0.0).scale(s.zoom);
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
        let spine = if side == 0 { x + CARD + GAP / 2.0 } else { x - GAP / 2.0 };
        let edge = p.t.text_secondary;
        let line = |x, y, w, h| el().absolute(x, y).size(w, h).fill(edge);
        drawing = drawing.child(line(spine, first, 1.0, span + 1.0))
            .child(line(if side == 0 { spine } else { spine - GAP / 2.0 }, center, GAP / 2.0, 1.0));
        for (j, &target) in visible.iter().enumerate() {
            let y = first + j as f32 * STEP;
            drawing = drawing.child(line(if side == 0 { x + CARD } else { spine }, y, GAP / 2.0, 1.0))
                .child(card(&s.graph.nodes[target], p, side, target).absolute(x, y - 31.0));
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
    col().grow(1.0).min_w(0.0).min_h(0.0).child(buttons)
        .child(col().key(format!("canvas-{}-{}", n.id, s.mode == Mode::Composition))
            .grow(1.0).min_h(0.0).min_w(0.0).clip_soft(0.0).scroll_xy()
            .child(el().size(width * s.zoom, height * s.zoom).child(drawing)))
}

fn card(n: &Node, p: Paint, side: usize, index: usize) -> El {
    let focus = side == 2;
    let tint = p.tint(n.kind);
    let card = col().key(format!("node-{side}-{}", n.id)).size(CARD, 62.0).radius(10.0)
        .fill(p.t.card).border(if focus { 2.0 } else { 1.0 }, if focus { tint } else { p.t.card_border })
        .px(12.0).justify_center().gap(5.0).help(n.name.clone())
        .child(text(n.kind.label()).font(type_::LABEL).color(tint))
        .child(text(&n.name).font(type_::TITLE).color(p.t.text).truncate_middle());
    if focus { card } else {
        card.role("button").label(n.name.clone()).focusable(true).hover_fill(p.t.control_track)
            .on_press(move |s: &mut State| s.select(index))
    }
}
