//! Native project browser, focused graph and type inspector.
mod inspector;
mod map;
use crate::{State, explore::{List, Tab}, graph::{Kind, Mode, Node}};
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
        tok::accent(match kind { Kind::Service => 0, Kind::Layer => 1, Kind::Effect | Kind::Stream => 4,
            Kind::Error => 2, Kind::Endpoint | Kind::Handler | Kind::Group => 3,
            Kind::Schema | Kind::Domain | Kind::Helper => 5, Kind::Component | Kind::Tool => 0, }, self.dark)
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
    if !s.projects.is_empty() && s.root.is_some() {
        toolbar = toolbar.child(p.button("show-recent", "Recent", s.recent_open, |s, _| s.recent_open = !s.recent_open));
    }
    if let Some(root) = &s.root {
        toolbar = toolbar.child(p.caption(root.display().to_string()).min_w(0.0).grow(1.0).truncate_middle())
            .child(p.caption(if s.loading { "Indexing…".into() } else {
                format!("{} files  ·  {} symbols", s.graph.files, s.graph.nodes.len())
            }))
            .child(p.button("refresh", "Refresh", false, |s, _| s.refresh()));
    }
    if s.selected.is_some() {
        toolbar = toolbar.child(p.button("export", "Save report…", false, State::export).help("Save Markdown with a Mermaid diagram  ⌘S"));
    }
    let mut window = col().w_full().h_full().fill(p.t.bg).child(toolbar);
    for notice in [&s.notice, &s.preference_error].into_iter().flatten() {
        window = window.child(text(notice).font(type_::BODY).color(p.t.text)
            .padding(12.0).wrap_anywhere().fill(p.t.control_off));
    }
    let mut body = row().grow(1.0).min_h(0.0).gap(1.0).child(sidebar(s, p));
    if let Some(i) = s.selected {
        let available = cx.layout_with("map-width", |r| r[2]).unwrap_or(680.0);
        body = body.child(map::panel(s, i, p, available)).child(inspector::panel(s, i, p));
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
    if !s.projects.is_empty() && (s.root.is_none() || s.recent_open) {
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
    if s.root.is_none() { return bar; }
    bar = bar.child(row().h(36.0).px(9.0).radius(8.0).center_y().fill(p.t.bg)
        .border(1.0, p.t.card_border).child(text_input(&s.query, type_::BODY).key("search")
            .label("Find a symptom, route or symbol").placeholder("Symptom, route or symbol", p.t.text_secondary)
            .color(p.t.text).grow(1.0).min_w(0.0)
            .on_edit(|s: &mut State| &mut s.query)
            .on_input_change(|s: &mut State, _| s.search())))
        .child(row().gap(3.0)
            .child(p.button("all", "All", s.inv.list == List::All, |s, _| s.show_list(List::All)))
            .child(p.button("checks", "Checks", s.inv.list == List::Checks, |s, _| s.show_list(List::Checks)))
            .child(p.button("changes", "Changes", s.inv.list == List::Changes, |s, _| s.show_list(List::Changes))))
        .child(row().gap(4.0)
            .child(p.button("kinds", s.filter.map_or("All kinds ▾", Kind::label), s.inv.choosing, |s, _| s.inv.choosing = !s.inv.choosing))
            .child(p.button("domains", "Domains", s.filter == Some(Kind::Domain), |s, _| s.set_kind(Some(Kind::Domain))))
            .child(el().grow(1.0))
            .child(p.button("clear", "×", false, |s, _| s.reset_search()).help("Clear search and result filters")));
    if s.inv.choosing {
        let mut choices = col().key("kind-list").min_h(0.0).grow(1.0).scroll(ScrollSpec { stick_bottom: false })
            .child(p.button("any", "All kinds", s.filter.is_none(), |s, _| s.set_kind(None)));
        for kind in Kind::ALL {
            let count = s.graph.nodes.iter().filter(|n| n.kind == kind).count();
            let label = format!("{}  ·  {count}", kind.label());
            choices = choices.child(p.button(kind.label(), &label, s.filter == Some(kind), move |s, _| s.set_kind(Some(kind))));
        }
        return bar.child(choices);
    }
    if let Some(domain) = &s.inv.domain {
        bar = bar.child(p.caption(format!("In {domain}")).truncate_middle());
    }
    if let Some(id) = &s.inv.impact && let Some(i) = s.graph.index(id) {
        bar = bar.child(p.caption(format!("May depend on {}", s.graph.nodes[i].name)).truncate_middle());
    }
    if s.inv.list == List::Changes {
        let changes = &s.inv.changes;
        bar = bar.child(p.caption(format!("{} new · {} edited · {} removed",
            changes.added.len(), changes.modified.len(), changes.removed.len())))
            .child(p.button("new-baseline", "Compare from now", false, |s, _| s.reset_baseline()));
        if !changes.removed.is_empty() {
            bar = bar.child(p.caption(format!("Removed  {}", changes.removed.join(", "))).truncate()
                .help(changes.removed.join("\n")));
        }
    }
    bar = bar.child(p.caption(format!("{} results", s.results.len())));
    if s.results.is_empty() {
        let explanation = match s.inv.list {
            List::Changes => "Edits appear here after a new snapshot arrives.",
            List::Impact => "No matching upstream dependencies.",
            List::Checks => "No matching wiring clues. Static checks cover only indexed declarations.",
            List::All => "Try a route fragment, error tag, status or file name.",
        };
        return bar.child(p.caption(explanation).wrap());
    }
    let query = s.query.text.trim().to_lowercase();
    let list_key = format!("results-{:?}-{:?}-{}-{}", s.inv.list, s.filter, query, s.inv.domain.as_deref().unwrap_or_default());
    bar.child(col().key(list_key).grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false })
        .child(col().key("symbols").w_full().growth(GrowthSpec::default())
            .virtual_rows(s.results.len(), ROW,
                |s: &State, i| Cow::Borrowed(&s.graph.nodes[s.results[i]].id),
                move |s: &State, i| {
                    let index = s.results[i];
                    let node = &s.graph.nodes[index];
                    let path = node.at.as_ref().map_or_else(|| node.detail.as_deref().unwrap_or("External type"), |at| at.file.as_str());
                    let hint = if !query.is_empty() {
                        node.steps.iter().find(|step| step.text.to_lowercase().contains(&query))
                            .map(|step| format!("L{} · {}", step.at.line, step.text))
                    } else { None };
                    let subtitle = match s.inv.list {
                        List::Checks => node.issues.first().cloned(),
                        List::Changes => Some(format!("{} · {}", if s.inv.changes.added.contains(&index) { "New" } else { "Edited" }, path)),
                        _ => hint,
                    }.unwrap_or_else(|| path.to_owned());
                    row().h(ROW).px(7.0).center_y().gap(9.0).radius(7.0)
                        .role("button").label(node.name.clone()).focusable(true)
                        .fill(if s.selected == Some(index) { p.t.control_off } else { p.t.card })
                        .help(format!("{} · {}\n{}", node.kind.label(), node.name, path))
                        .hover_fill(p.t.control_track).on_press(move |s: &mut State| {
                            s.select(index);
                            s.inv.tab = Tab::Details;
                        })
                        .child(el().size(7.0, 7.0).radius(3.5).fill(p.tint(node.kind)))
                        .child(col().min_w(0.0).grow(1.0).gap(3.0)
                            .child(text(&node.name).font(type_::TITLE).color(p.t.text).truncate())
                            .child(p.caption(subtitle).truncate_middle()))
                })))
}
