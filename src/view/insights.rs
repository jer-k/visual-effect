use super::*;
use crate::workspace::{Entry, Section};

pub(super) fn panel(s: &State, i: usize, p: Paint, area: [f32; 2]) -> El {
    let mut nav = row().h(43.).px(8.).center_y().gap(2.).fill(p.t.card);
    for (key, label, view) in [
        ("graph", "Graph", View::Graph),
        ("features", "Features", View::Features),
        ("errors", "Errors", View::Errors),
        ("flow", "Data flow", View::Flow),
        ("git", "Git", View::Git),
        ("runtime", "Runtime", View::Runtime),
    ] {
        nav = nav.child(
            p.button(
                &format!("view-{key}"),
                label,
                s.desk.view == view,
                move |s, _| s.switch(view),
            )
            .grow(1.),
        );
    }
    let mut body = col().grow(1.).min_h(0.).min_w(0.).gap(1.).child(nav);
    if s.desk.view == View::Graph {
        if s.live.file.is_some() {
            body = body.child(controls(s, p));
        }
        return body.child(map::panel(s, i, p, area));
    }
    let n = &s.graph.nodes[i];
    let mut panel = col().grow(1.).min_w(0.).min_h(0.).fill(p.t.bg);
    if s.desk.view == View::Runtime {
        return body.child(runtime(s, p, panel));
    }
    let mut sheet = col()
        .key(format!("sheet-{:?}-{i}-{:?}", s.desk.view, s.desk.focus))
        .min_h(0.)
        .grow(1.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(18.)
        .gap(14.);
    let (heading, hint, sections) = match s.desk.view {
        View::Features => (
            format!("{}  /  Feature map", n.domain),
            "Grouped by area and source path. Test matches are based on filenames.",
            s.graph.features.get(&n.domain),
        ),
        View::Flow => (
            n.name.clone(),
            "Follow the write into the next screen update. Method and subscription matches are inferred.",
            s.graph.flows.get(&n.id),
        ),
        View::Errors => (
            n.name.clone(),
            "Follow the typed error and inspect where it is caught or converted. Possible boundaries need verification.",
            s.graph.failures.get(&n.id),
        ),
        View::Git => {
            panel = panel.child(git(s, p));
            let d = &s.desk;
            let title = d
                .diff
                .as_ref()
                .map_or("Architecture diff", |diff| &diff.title);
            let hint = if d.busy {
                "Reading Git objects and analyzing both revisions…"
            } else if let Some(err) = &d.error {
                err
            } else if d.diff.is_some() {
                "Select a symbol to inspect its working tree definition."
            } else {
                "Compare two local commits, branches or fetched PR refs. Leave the second field blank to include local edits. Both sides use installed dependencies."
            };
            (title.to_owned(), hint, d.diff.as_ref().map(|d| &d.sections))
        }
        _ => unreachable!(),
    };
    if matches!(s.desk.view, View::Features | View::Errors | View::Flow) && sections.is_none() {
        return body.child(
            panel.child(
                sheet.child(title("Nothing indexed here", p)).child(
                    p.caption("Select an available item in the sidebar or open another project.")
                        .wrap(),
                ),
            ),
        );
    }
    sheet = sheet.child(
        col()
            .gap(6.)
            .child(title(&heading, p))
            .child(p.caption(hint).wrap_anywhere()),
    );
    if let Some(sections) = sections {
        if sections.is_empty() {
            sheet = sheet.child(p.caption(if s.desk.view == View::Git {
                "No architectural changes found."
            } else {
                "No matching sites were indexed."
            }));
        }
        if !sections.is_empty() {
            sheet = sheet.child(overview(s, p, sections));
        }
        let mut visible = 0;
        for (j, section) in sections.iter().enumerate() {
            if s.desk
                .focus
                .is_none_or(|bucket| bucket == category(s.desk.view, &section.title))
            {
                sheet = sheet.child(group(s, p, j, section));
                visible += 1;
            }
        }
        if visible == 0 && s.desk.focus.is_some() {
            sheet = sheet.child(
                p.caption(
                    "No sites found in this group. Select the group again to see all evidence.",
                )
                .wrap(),
            );
        }
    }
    body.child(panel.child(sheet))
}

// Keep the entire investigation visible at a glance, even for large domains.
fn category(view: View, name: &str) -> usize {
    match (view, name) {
        (View::Features, "Screens & components" | "Commands" | "Queries" | "API clients") => 0,
        (
            View::Features,
            "HTTP contracts" | "Handlers" | "Services" | "API groups" | "MCP tools" | "Layers",
        ) => 1,
        (View::Features, "Related tests") => 3,
        (View::Flow, "Client & command" | "HTTP write") => 0,
        (View::Flow, "Possible implementation" | "Notification sites") => 1,
        (View::Flow, "Check manually") => 3,
        (View::Errors, "Construction sites" | "Other references") => 0,
        (View::Errors, "Typed propagation") => 1,
        (View::Errors, "Possible user-visible paths") => 3,
        (View::Git, "Changed") => 0,
        (View::Git, "Added" | "Removed") => 1,
        (View::Git, "New wiring warnings") => 3,
        _ => 2,
    }
}

fn overview(s: &State, p: Paint, sections: &[Section]) -> El {
    let labels = match s.desk.view {
        View::Features => [
            ("Interface", Kind::Component),
            ("Backend", Kind::Service),
            ("Data & logic", Kind::Schema),
            ("Tests", Kind::Helper),
        ],
        View::Errors => [
            ("Sources", Kind::Error),
            ("Escapes", Kind::Effect),
            ("Handling", Kind::Handler),
            ("UI & API", Kind::Component),
        ],
        View::Flow => [
            ("Request", Kind::Endpoint),
            ("Server", Kind::Service),
            ("Refresh", Kind::Stream),
            ("Gaps", Kind::Error),
        ],
        _ => [
            ("Edited", Kind::Effect),
            ("Add / remove", Kind::Layer),
            ("Consumers", Kind::Component),
            ("Warnings", Kind::Error),
        ],
    };
    let mut bar = row().gap(6.);
    for (k, (label, kind)) in labels.into_iter().enumerate() {
        let count: usize = sections
            .iter()
            .filter(|section| category(s.desk.view, &section.title) == k)
            .map(|section| section.items.len())
            .sum();
        let active = s.desk.focus == Some(k);
        bar = bar.child(
            col()
                .grow(1.)
                .w(0.)
                .min_w(0.)
                .gap(5.)
                .padding(9.)
                .radius(9.)
                .key(format!("overview-{k}"))
                .role("button")
                .focusable(true)
                .label(label)
                .help(if active {
                    "Show all sections".to_owned()
                } else {
                    format!("Filter to {label}")
                })
                .fill(if active { p.selected() } else { p.t.card })
                .border(1., if active { p.accent() } else { p.t.card_border })
                .hover_fill(p.selected())
                .on_press(move |s: &mut State| s.desk.focus = (!active).then_some(k))
                .child(
                    row()
                        .center_y()
                        .gap(6.)
                        .child(p.icon(kind, 15.))
                        .child(text(count.to_string()).font(type_::TITLE).color(p.t.text)),
                )
                .child(p.caption(label).truncate()),
        );
    }
    bar
}

fn title(value: &str, p: Paint) -> El {
    text(value)
        .font(TextStyle::new(21., 650.))
        .color(p.t.text)
        .wrap_anywhere()
}

fn group(s: &State, p: Paint, j: usize, section: &Section) -> El {
    let name = section.title.clone();
    let count = section.items.len();
    let more = s.desk.toggled.contains(&name);
    let limit = if s.desk.view == View::Features { 2 } else { 4 };
    let mut header = row()
        .center_y()
        .gap(8.)
        .h(30.)
        .child(text(&name).font(type_::TITLE).color(p.t.text))
        .child(
            p.caption(count.to_string())
                .px(6.)
                .radius(5.)
                .fill(p.t.control_track),
        );
    if count > limit {
        header = header.child(el().grow(1.)).child(p.button(
            &format!("expand-section-{j}"),
            if more { "Show less" } else { "Show all" },
            false,
            move |s, _| {
                if !s.desk.toggled.remove(&name) {
                    s.desk.toggled.insert(name.clone());
                }
            },
        ));
    }
    let mut list = col().gap(4.).child(header);
    for (k, item) in section
        .items
        .iter()
        .take(if more { count } else { limit })
        .enumerate()
    {
        list = list.child(entry(s, p, item, format!("item-{j}-{k}")));
    }
    list
}

fn entry(s: &State, p: Paint, item: &Entry, key: String) -> El {
    let index = item.id.as_ref().and_then(|id| s.graph.index(id));
    let mut line = row()
        .min_w(0.)
        .grow(1.)
        .center_y()
        .gap(9.)
        .padding(9.)
        .radius(8.);
    if index.is_none()
        && let Some(at) = item.at.clone()
    {
        line = line
            .key(&key)
            .role("button")
            .label(&item.title)
            .focusable(true)
            .hover_fill(p.selected())
            .on_press(move |s: &mut State| s.goto(&at));
    }
    if let Some(i) = index {
        line = line
            .key(&key)
            .role("button")
            .label(&item.title)
            .focusable(true)
            .fill(if Some(i) == s.inv.inspect {
                p.selected()
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(p.selected())
            .on_press(move |s: &mut State| {
                s.inv.inspect = Some(i);
                s.inv.tab = Tab::Details;
            })
            .child(p.icon(s.graph.nodes[i].kind, 17.));
    }
    let mut content = col().grow(1.).min_w(0.).gap(4.).child(
        text(&item.title)
            .font(type_::TITLE)
            .color(p.t.text)
            .wrap_anywhere(),
    );
    if !item.note.is_empty() {
        content = content.child(p.caption(&item.note).wrap_anywhere());
    }
    let mut card = row()
        .center_y()
        .radius(8.)
        .fill(p.t.card)
        .border(1., p.t.card_border)
        .child(line.child(content));
    if let Some(at) = item.at.clone() {
        let destination = format!("{}:{}", at.file, at.line);
        card = card.child(
            p.button(
                &format!("jump-{key}"),
                &format!("L{} ↗", at.line),
                false,
                move |s, _| s.goto(&at),
            )
            .help(destination),
        );
    }
    card
}

fn git(s: &State, p: Paint) -> El {
    let mut row = row().px(12.).gap(8.).h(54.).center_y().fill(p.t.card);
    for base in [true, false] {
        if !base {
            row = row.child(p.caption("→"));
        }
        let label = if base { "Base ref" } else { "Working tree" };
        row = row.child(row_input(
            text_input(if base { &s.desk.base } else { &s.desk.tip }, type_::BODY)
                .key(if base { "git-base" } else { "git-tip" })
                .single_line()
                .label(label)
                .placeholder(label, p.t.text_secondary)
                .color(p.t.text)
                .grow(1.)
                .min_w(0.)
                .on_edit(move |s: &mut State| {
                    if base {
                        &mut s.desk.base
                    } else {
                        &mut s.desk.tip
                    }
                })
                .on_submit(|s: &mut State, _| s.compare()),
            p,
        ));
    }
    row.child(p.button(
        "compare",
        if s.desk.busy { "Reading…" } else { "Compare" },
        true,
        |s, _| s.compare(),
    ))
}
fn row_input(input: El, p: Paint) -> El {
    row()
        .grow(1.)
        .min_w(0.)
        .h(32.)
        .center_y()
        .px(9.)
        .radius(7.)
        .fill(p.t.bg)
        .border(1., p.t.card_border)
        .child(input)
}

fn controls(s: &State, p: Paint) -> El {
    let live = &s.live;
    let mut bar = row().h(40.).px(9.).gap(3.).center_y().fill(p.t.card);
    if live.current().is_empty() {
        return bar.child(p.caption("Waiting for spans…"));
    }
    let pos = live.position();
    bar = bar
        .child(
            p.button("previous-trace", "‹", false, move |s, _| {
                s.live.select(pos.saturating_sub(1))
            })
            .help("Previous trace"),
        )
        .child(p.caption(format!("{} / {}", pos + 1, live.traces.len())))
        .child(
            p.button("next-trace", "›", false, move |s, _| {
                s.live.select(pos + 1)
            })
            .help("Next trace"),
        )
        .child(el().grow(1.))
        .child(p.button(
            "replay",
            if live.playing { "Pause" } else { "Replay" },
            live.playing,
            |s, _| {
                if s.live.playing {
                    s.live.playing = false;
                    return;
                }
                s.live.playing = s.worker.is_some();
                s.step_span(0);
                s.live.replay += 1;
                if s.live.playing {
                    s.request(crate::worker::Request::Replay(s.live.replay));
                }
            },
        ))
        .child(p.button("step-span", "Step", false, |s, _| {
            s.live.playing = false;
            s.step_span(
                s.live
                    .cursor
                    .map_or(0, |i| (i + 1) % s.live.current().len()),
            );
        }))
        .child(
            p.button("latest-trace", "Latest", live.pinned.is_none(), |s, _| {
                s.live.select(s.live.traces.len())
            }),
        )
        .child(p.button("overlay", "Overlay", live.overlay, |s, _| {
            s.live.overlay = !s.live.overlay
        }));
    bar
}

fn runtime(s: &State, p: Paint, mut panel: El) -> El {
    let live = &s.live;
    let mut bar = row()
        .h(48.)
        .px(10.)
        .center_y()
        .gap(5.)
        .fill(p.t.card)
        .child(p.button("follow", "Follow file…", true, State::pick_spans));
    if let Some(path) = &live.file {
        bar = bar
            .child(
                p.caption(path.display().to_string())
                    .grow(1.)
                    .min_w(0.)
                    .truncate_head(),
            )
            .child(p.button("disconnect", "Stop", false, |s, _| s.attach(None)));
    } else {
        bar = bar.child(p.button("load-demo", "Load example", false, |s, _| {
            s.attach(Some(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("examples/investigation/forecast.jsonl"),
            ));
        }));
    }
    panel = panel.child(bar);
    if live.file.is_some() {
        panel = panel.child(controls(s, p));
    }
    let spans = live.current();
    let mut content = col()
        .key(format!(
            "timeline-{}",
            spans.first().map_or("", |span| &span.trace)
        ))
        .min_h(0.)
        .grow(1.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(16.)
        .gap(8.);
    let Some(first) = spans.first() else {
        let help=live.issue.as_deref().unwrap_or("Use the local Effect tracer to record spans to a JSONL file. Select the file to follow new requests, or explore a recorded forecast request.");
        return panel.child(
            content
                .child(title("Follow a request", p))
                .child(p.caption(help).wrap_anywhere()),
        );
    };
    if let Some(err) = &live.issue {
        content = content.child(p.caption(err).wrap_anywhere());
    }
    content = content.child(title(&first.name, p)).child(
        p.caption(format!(
            "{} spans  ·  {} failed  ·  {}",
            spans.len(),
            spans.iter().filter(|span| span.status == "failed").count(),
            first.trace
        ))
        .truncate_middle(),
    );
    let end = spans
        .iter()
        .map(|span| (span.start - first.start) as f64 / 1000. + span.duration.unwrap_or(0.))
        .fold(0.1, f64::max);
    let mut depths = std::collections::HashMap::new();
    for (i, span) in spans.iter().enumerate() {
        let depth = span
            .parent
            .as_ref()
            .and_then(|id| depths.get(id))
            .map_or(0, |d: &usize| *d + 1);
        depths.insert(span.id.clone(), depth);
        let matched = span.resolve(&s.graph);
        let color = if span.status == "failed" {
            p.tint(Kind::Error)
        } else {
            p.tint(Kind::Stream)
        };
        let x = (((span.start - first.start) as f64 / 1000.) / end * 112.) as f32;
        let width = (span.duration.unwrap_or(0.) / end * 112.) as f32;
        let mut row = row()
            .key(format!("span-{i}"))
            .role("button")
            .label(&span.name)
            .focusable(true)
            .center_y()
            .padding(10.)
            .gap(9.)
            .radius(8.)
            .fill(if live.cursor == Some(i) {
                p.selected()
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(p.selected())
            .on_press(move |s: &mut State| {
                s.live.playing = false;
                s.step_span(i);
                s.inv.tab = Tab::Details;
            })
            .child(el().w(depth.min(6) as f32 * 9.));
        if let Some(index) = matched {
            row = row.child(p.icon(s.graph.nodes[index].kind, 16.));
        }
        let note = if matched.is_some() {
            span.label()
        } else {
            format!("{} · unmatched", span.label())
        };
        content = content.child(
            row.child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(4.)
                    .child(
                        text(&span.name)
                            .font(type_::TITLE)
                            .color(p.t.text)
                            .truncate_middle(),
                    )
                    .child(text(note).font(type_::LABEL).color(color).wrap_anywhere()),
            )
            .child(
                el().size(114., 7.)
                    .radius(4.)
                    .fill(p.t.control_track)
                    .child(
                        el().absolute(x, 0.)
                            .size(width.max(2.), 7.)
                            .radius(4.)
                            .fill(color),
                    ),
            ),
        );
    }
    panel.child(content)
}
