//! Native project browser, focused graph and type inspector.
mod insights;
mod inspector;
use crate::workspace::View;
mod map;
mod style;
use crate::{
    State,
    explore::{List, Tab},
    graph::{Kind, Mode, Node},
};
use rune::{
    Color, Cx, El, GrowthSpec, ScrollSpec, TextStyle, Tx, col, el, row, text, text_input,
    tok::{self, Theme, type_},
};
use std::borrow::Cow;
use std::path::PathBuf;

const ROW: f32 = 49.0;
#[derive(Clone, Copy)]
struct Paint {
    t: Theme,
    dark: bool,
}

pub fn window(s: &State, cx: &mut Cx<State>) -> El {
    let p = Paint::new(cx.system_dark());
    let mut toolbar = row()
        .h(54.0)
        .px(16.0)
        .gap(10.0)
        .center_y()
        .fill(p.t.card)
        .child(el().w(62.0))
        .child(p.logo(26.))
        .child(
            text("Visual Effect")
                .font(TextStyle::new(15.0, 650.0))
                .color(p.t.text),
        );
    if let Some(root) = &s.root {
        let name = root
            .file_name()
            .unwrap_or(root.as_os_str())
            .to_string_lossy();
        toolbar = toolbar
            .child(el().w(1.).h(18.).fill(p.t.card_border))
            .child(style::glyph(style::FOLDER, 16., p.t.text_secondary))
            .child(
                text(name.to_string())
                    .font(type_::TITLE)
                    .color(p.t.text)
                    .truncate_middle()
                    .min_w(0.)
                    .help(root.display().to_string()),
            )
            .child(p.caption(if s.loading {
                "Indexing…".into()
            } else {
                format!(
                    "{} files  ·  {} symbols",
                    s.graph.files,
                    s.graph
                        .nodes
                        .iter()
                        .filter(|n| n.kind != Kind::Domain)
                        .count()
                )
            }))
            .child(el().grow(1.));
        if !s.projects.is_empty() {
            toolbar = toolbar.child(p.button("show-recent", "Recent", s.recent_open, |s, _| {
                s.recent_open = !s.recent_open
            }));
        }
        toolbar = toolbar
            .child(
                p.button("open", "Open…", false, State::pick)
                    .help("Open project  ⌘O"),
            )
            .child(
                p.button("refresh", "Refresh", false, |s, _| s.refresh())
                    .help("Reindex project  ⌘R"),
            );
    }
    if s.selected.is_some() {
        toolbar = toolbar.child(
            p.button("export", "Save report…", false, State::export)
                .border(1., p.t.card_border)
                .help("Save Markdown with a Mermaid diagram  ⌘S"),
        );
    }
    let mut window = col()
        .w_full()
        .h_full()
        .fill(p.t.card_border)
        .gap(1.)
        .child(toolbar);
    for notice in [&s.notice, &s.preference_error].into_iter().flatten() {
        window = window.child(
            text(notice)
                .font(type_::BODY)
                .color(p.t.text)
                .padding(12.0)
                .wrap_anywhere()
                .fill(p.t.control_off),
        );
    }
    let mut body = row().grow(1.0).min_h(0.0).gap(1.0);
    if let Some(i) = s.selected {
        let area = cx
            .layout_with("map-width", |r| [r[2], r[3]])
            .unwrap_or([730., 740.]);
        body = body
            .child(sidebar(s, p))
            .child(insights::panel(s, i, p, area))
            .child(inspector::panel(s, s.inv.inspect.unwrap_or(i), p));
    } else {
        let title = if s.loading {
            "Reading TypeScript projects…"
        } else if s.root.is_none() {
            "Explore an Effect project"
        } else if s.notice.is_some() {
            "Couldn’t index this folder"
        } else {
            "No Effect symbols found"
        };
        let mut welcome = col()
            .min_w(0.0)
            .grow(1.0)
            .center()
            .gap(15.0)
            .fill(p.t.bg)
            .child(p.logo(64.))
            .child(
                text(title)
                    .font(TextStyle::new(25.0, 650.0))
                    .color(p.t.text),
            )
            .child(
                text("Follow a request, inspect its dependencies and find where it can fail.")
                    .font(type_::BODY)
                    .color(p.t.text_secondary),
            );
        if !s.loading {
            welcome = welcome
                .child(
                    row()
                        .gap(8.)
                        .center()
                        .child(
                            p.button("choose", "Open folder…", true, State::pick)
                                .h(36.)
                                .px(14.),
                        )
                        .child(
                            p.button("example", "Explore example", false, |s, _| {
                                s.open(
                                    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                                        .join("examples/investigation"),
                                );
                            })
                            .h(36.)
                            .px(14.)
                            .fill(p.t.card)
                            .border(1., p.t.card_border),
                        ),
                )
                .child(p.caption("Select a TypeScript folder with Effect v4 installed."));
        }
        if !s.projects.is_empty() {
            welcome = welcome.child(recent(s, p).w(345.));
        }
        body = body.child(welcome);
    }
    window.child(body)
}

fn recent(s: &State, p: Paint) -> El {
    let mut recent = col()
        .key("recent")
        .h((s.projects.len().min(3) * 32) as f32)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    for (i, root) in s.projects.iter().enumerate() {
        let path = root.clone();
        let name = root
            .file_name()
            .unwrap_or(root.as_os_str())
            .to_string_lossy();
        let active = s.root.as_ref() == Some(root);
        recent = recent.child(
            row()
                .key(format!("project-{i}"))
                .h(32.0)
                .center_y()
                .px(8.0)
                .radius(6.0)
                .focusable(true)
                .role("button")
                .label(name.to_string())
                .help(root.display().to_string())
                .hover_fill(p.t.control_track)
                .on_press(move |s: &mut State| s.open(path.clone()))
                .child(
                    text(name.to_string())
                        .font(type_::TITLE)
                        .truncate()
                        .color(if active {
                            p.tint(Kind::Service)
                        } else {
                            p.t.text
                        }),
                ),
        );
    }
    col()
        .gap(6.)
        .child(p.caption("Recent projects"))
        .child(recent)
}

fn sidebar(s: &State, p: Paint) -> El {
    let mut bar = col()
        .w(252.0)
        .min_h(0.0)
        .padding(12.0)
        .gap(8.0)
        .fill(p.t.card);
    if !s.projects.is_empty() && s.recent_open {
        bar = bar.child(recent(s, p));
    }
    bar = bar.child(
        row()
            .h(36.0)
            .px(9.0)
            .radius(8.0)
            .center_y()
            .fill(p.t.bg)
            .border(1.0, p.t.card_border)
            .gap(6.)
            .child(style::glyph(style::SEARCH, 16., p.t.text_secondary))
            .child(
                text_input(&s.query, type_::BODY)
                    .key("search")
                    .single_line()
                    .label("Find a symptom, route or symbol")
                    .placeholder("Symptom, route or symbol", p.t.text_secondary)
                    .color(p.t.text)
                    .grow(1.0)
                    .min_w(0.0)
                    .on_edit(|s: &mut State| &mut s.query)
                    .on_input_change(|s: &mut State, _| s.search())
                    .on_submit(|s: &mut State, _| {
                        if let Some(&i) = s.results.first() {
                            s.select(i);
                            s.inv.tab = Tab::Details;
                        }
                    }),
            ),
    );
    if matches!(s.desk.view, View::Features | View::Flow | View::Errors) {
        bar = bar.child(
            row()
                .center_y()
                .child(p.caption(match s.desk.view {
                    View::Flow => "Write endpoints",
                    View::Errors => "Error types",
                    _ => "Feature domains",
                }))
                .child(el().grow(1.))
                .child(p.button("clear", "Clear", false, |s, _| {
                    s.query.clear();
                    s.search()
                })),
        );
    } else {
        bar = bar
            .child(
                row()
                    .gap(2.0)
                    .padding(3.)
                    .radius(9.)
                    .fill(p.t.bg)
                    .child(
                        p.button("all", "All", s.inv.list == List::All, |s, _| {
                            s.show_list(List::All)
                        })
                        .grow(1.),
                    )
                    .child(
                        p.button("checks", "Checks", s.inv.list == List::Checks, |s, _| {
                            s.show_list(List::Checks)
                        })
                        .grow(1.),
                    )
                    .child(
                        p.button("changes", "Changes", s.inv.list == List::Changes, |s, _| {
                            s.show_list(List::Changes)
                        })
                        .grow(1.),
                    ),
            )
            .child(
                row()
                    .gap(4.0)
                    .child(p.button(
                        "kinds",
                        s.filter.map_or("All kinds ▾", Kind::label),
                        s.inv.choosing,
                        |s, _| s.inv.choosing = !s.inv.choosing,
                    ))
                    .child(p.button(
                        "domains",
                        "Domains",
                        s.filter == Some(Kind::Domain),
                        |s, _| s.set_kind(Some(Kind::Domain)),
                    ))
                    .child(el().grow(1.0))
                    .child(
                        p.button("clear", "×", false, |s, _| s.reset_search())
                            .help("Clear search and result filters"),
                    ),
            );
    }
    if s.inv.choosing {
        let mut choices = col()
            .key("kind-list")
            .min_h(0.0)
            .grow(1.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(p.button("any", "All kinds", s.filter.is_none(), |s, _| {
                s.set_kind(None)
            }));
        for kind in Kind::ALL {
            let count = s.graph.nodes.iter().filter(|n| n.kind == kind).count();
            let label = format!("{}  ·  {count}", kind.label());
            choices = choices.child(p.button(
                kind.label(),
                &label,
                s.filter == Some(kind),
                move |s, _| s.set_kind(Some(kind)),
            ));
        }
        return bar.child(choices);
    }
    if let Some(domain) = &s.inv.domain {
        bar = bar.child(p.caption(format!("In {domain}")).truncate_middle());
    }
    if let Some(id) = &s.inv.impact
        && let Some(i) = s.graph.index(id)
    {
        bar = bar.child(p.caption(format!("May depend on {}", s.graph.nodes[i].name)).truncate_middle())
            .child(p.button("shared", if s.inv.include_shared {"Including shared outputs"} else {"Include shared outputs"}, s.inv.include_shared,
                |s,_|s.toggle_shared()).help("Follow every service supplied by multi-output layers. This can add unrelated results."));
    }
    if s.inv.list == List::Changes {
        let changes = &s.inv.changes;
        bar = bar
            .child(p.caption(format!(
                "{} new · {} edited · {} removed",
                changes.added.len(),
                changes.modified.len(),
                changes.removed.len()
            )))
            .child(p.button("new-baseline", "Compare from now", false, |s, _| {
                s.reset_baseline()
            }));
        if !changes.removed.is_empty() {
            bar = bar.child(
                p.caption(format!("Removed  {}", changes.removed.join(", ")))
                    .truncate()
                    .help(changes.removed.join("\n")),
            );
        }
    }
    bar = bar.child(
        row()
            .px(6.)
            .h(22.)
            .center_y()
            .child(p.caption(match s.inv.list {
                List::Checks => "Wiring checks",
                List::Changes => "Changed symbols",
                List::Impact => "Potential consumers",
                _ if s.filter == Some(Kind::Domain) => "Domains",
                _ if !s.query.text.is_empty() => "Search results",
                _ => "Symbols",
            }))
            .child(el().grow(1.))
            .child(p.caption(s.results.len().to_string())),
    );
    if s.results.is_empty() {
        let explanation = match s.inv.list {
            List::Changes => "Edits appear here after a new snapshot arrives.",
            List::Impact => "No matching upstream dependencies.",
            List::Checks => {
                "No matching wiring clues. Static checks cover only indexed declarations."
            }
            List::All => "Try a route fragment, error tag, status or file name.",
        };
        return bar.child(p.caption(explanation).wrap());
    }
    let query = s.query.text.trim().to_lowercase();
    let list_key = format!(
        "results-{:?}-{:?}-{}-{}",
        s.inv.list,
        s.filter,
        query,
        s.inv.domain.as_deref().unwrap_or_default()
    );
    bar.child(
        col()
            .key(list_key)
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(
                col()
                    .key("symbols")
                    .w_full()
                    .growth(GrowthSpec::default())
                    .virtual_rows(
                        s.results.len(),
                        ROW,
                        |s: &State, i| Cow::Borrowed(&s.graph.nodes[s.results[i]].id),
                        move |s: &State, i| {
                            let index = s.results[i];
                            let node = &s.graph.nodes[index];
                            let path = node.at.as_ref().map_or_else(
                                || node.detail.as_deref().unwrap_or("External type"),
                                |at| at.file.as_str(),
                            );
                            let hint = if !query.is_empty()
                                && !node.name.to_lowercase().contains(&query)
                            {
                                node.steps
                                    .iter()
                                    .find(|step| step.text.to_lowercase().contains(&query))
                                    .map(|step| format!("L{} · {}", step.at.line, step.text))
                            } else {
                                None
                            };
                            let subtitle = match s.inv.list {
                                List::Impact => Some(format!(
                                    "{} · {}",
                                    match s.inv.impact_walk.distance[&index] {
                                        1 => "Direct".to_string(),
                                        depth => format!("{depth} hops"),
                                    },
                                    node.domain
                                )),
                                List::Checks => node.issues.first().cloned(),
                                List::Changes => Some(format!(
                                    "{} · {}",
                                    if s.inv.changes.added.contains(&index) {
                                        "New"
                                    } else {
                                        "Edited"
                                    },
                                    path
                                )),
                                _ => hint.or_else(|| {
                                    node.at.as_ref().map(|at| {
                                        format!(
                                            "{} · {}:{}",
                                            node.domain,
                                            at.file.rsplit('/').next().unwrap_or(&at.file),
                                            at.line
                                        )
                                    })
                                }),
                            }
                            .unwrap_or_else(|| path.to_owned());
                            row()
                                .h(ROW)
                                .px(7.0)
                                .center_y()
                                .gap(9.0)
                                .radius(7.0)
                                .role("button")
                                .label(node.name.clone())
                                .focusable(true)
                                .fill(if s.selected == Some(index) {
                                    p.selected()
                                } else {
                                    p.t.card
                                })
                                .help(format!("{} · {}\n{}", node.kind.label(), node.name, path))
                                .hover_fill(p.t.control_track)
                                .on_press(move |s: &mut State| {
                                    s.select(index);
                                    s.inv.tab = Tab::Details;
                                })
                                .child(p.icon(node.kind, 17.))
                                .child(
                                    col()
                                        .min_w(0.0)
                                        .grow(1.0)
                                        .gap(3.0)
                                        .child(
                                            text(&node.name)
                                                .font(type_::TITLE)
                                                .color(p.t.text)
                                                .truncate(),
                                        )
                                        .child(p.caption(subtitle).truncate_middle()),
                                )
                        },
                    ),
            ),
    )
}
