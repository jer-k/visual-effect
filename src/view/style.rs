use super::*;
use rune::{LineCap, Shape, canvas, oklch};

pub(super) fn glyph(d: &str, size: f32, color: Color) -> El {
    canvas(
        Shape::new()
            .stroke_svg(d, 1.8, LineCap::Round, color)
            .view_box(24., 24.),
    )
    .size(size, size)
}

pub(super) const FOLDER: &str =
    "M3 6Q3 4 5 4H10L12 7H19Q21 7 21 9V18Q21 20 19 20H5Q3 20 3 18ZM3 10H21";
pub(super) const SEARCH: &str =
    "M16.5 16.5L21 21M18 10.5A7.5 7.5 0 1 1 3 10.5A7.5 7.5 0 1 1 18 10.5";
pub(super) const TREE: &str = "M4 3H10V9H4ZM14 15H20V21H14ZM7 9V16Q7 18 9 18H14M14 3H20V9H14Z";
pub(super) const GRAPH: &str =
    "M2 9H8V15H2ZM16 2H22V8H16ZM16 16H22V22H16ZM8 12C13 12 11 5 16 5M8 12C13 12 11 19 16 19";
const LAYERS: &str = "M2 7L12 2L22 7L12 12ZM2 12L12 17L22 12M2 17L12 22L22 17";

fn symbol(kind: Kind) -> &'static str {
    match kind {
        Kind::Layer => LAYERS,
        Kind::Service => "M3 7L12 2L21 7V17L12 22L3 17ZM3 7L12 12L21 7M12 12V22",
        Kind::Effect => "M14 2L4 14H11L10 22L20 10H13Z",
        Kind::Error => "M12 3L22 20H2ZM12 9V13M12 16V16.5",
        Kind::Stream => "M2 7C9 1 15 13 22 7M2 13C9 7 15 19 22 13M2 19C9 13 15 25 22 19",
        Kind::Endpoint => "M3 8H20M15 3L20 8L15 13M21 16H4M9 11L4 16L9 21",
        Kind::Handler => "M7 4H3V20H7M17 4H21V20H17M8 12H16M13 9L16 12L13 15",
        Kind::Schema => {
            "M9 3H7Q5 3 5 6V9Q5 12 2 12Q5 12 5 15V18Q5 21 7 21H9M15 3H17Q19 3 19 6V9Q19 12 22 12Q19 12 19 15V18Q19 21 17 21H15"
        }
        Kind::Helper => "M7 7L2 12L7 17M17 7L22 12L17 17M14 4L10 20",
        Kind::Component => "M3 4H21V20H3ZM3 9H21M10 9V20",
        Kind::Group => FOLDER,
        Kind::Tool => {
            "M5 7H19Q21 7 21 9V18Q21 20 19 20H5Q3 20 3 18V9Q3 7 5 7M12 7V3M9 13V15M15 13V15"
        }
        Kind::Domain => "M3 3H10V10H3ZM14 3H21V10H14ZM3 14H10V21H3ZM14 14H21V21H14Z",
    }
}

impl Paint {
    pub(super) fn new(dark: bool) -> Self {
        let mut t = tok::theme(dark);
        let shade = |light, night, chroma| oklch(if dark { night } else { light }, chroma, 265.);
        t.bg = shade(0.972, 0.195, 0.012);
        t.card = shade(1., 0.242, if dark { 0.015 } else { 0. });
        t.card_border = shade(0.89, 0.345, 0.019);
        t.text = shade(0.275, 0.955, 0.022);
        t.text_secondary = shade(0.51, 0.745, 0.032);
        t.control_track = shade(0.935, 0.30, 0.019);
        t.control_off = shade(0.918, 0.345, 0.038);
        Self { t, dark }
    }

    pub(super) fn tint(self, kind: Kind) -> Color {
        let hue = match kind {
            Kind::Service => 255.,
            Kind::Layer => 301.,
            Kind::Effect => 159.,
            Kind::Stream => 186.,
            Kind::Error => 15.,
            Kind::Endpoint => 52.,
            Kind::Handler => 35.,
            Kind::Group => 68.,
            Kind::Schema => 212.,
            Kind::Domain => 272.,
            Kind::Helper => 240.,
            Kind::Component => 329.,
            Kind::Tool => 192.,
        };
        let chroma = if kind == Kind::Helper {
            0.045
        } else if self.dark {
            0.133
        } else {
            0.162
        };
        rune::oklch_mapped(if self.dark { 0.775 } else { 0.524 }, chroma, hue)
    }

    pub(super) fn accent(self) -> Color {
        self.tint(Kind::Domain)
    }
    pub(super) fn selected(self) -> Color {
        self.t
            .card
            .mix(self.accent(), if self.dark { 0.115 } else { 0.135 })
    }
    pub(super) fn icon(self, kind: Kind, size: f32) -> El {
        glyph(symbol(kind), size, self.tint(kind))
    }

    pub(super) fn logo(self, size: f32) -> El {
        row()
            .size(size, size)
            .center()
            .radius(size * 0.26)
            .fill(oklch(0.55, 0.21, 274.))
            .child(glyph(LAYERS, size * 0.73, oklch(1., 0., 0.)))
    }

    pub(super) fn caption(self, value: impl Into<String>) -> El {
        text(value).font(type_::LABEL).color(self.t.text_secondary)
    }

    pub(super) fn button(
        self,
        key: &str,
        label: &str,
        active: bool,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let primary = matches!(key, "choose" | "source");
        let color = if primary {
            oklch(1., 0., 0.)
        } else if active {
            self.accent()
        } else {
            self.t.text
        };
        let mut button = row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .h(30.0)
            .px(8.0)
            .gap(5.0)
            .center()
            .radius(7.0)
            .fill(if primary {
                oklch(0.53, 0.21, 274.)
            } else if active {
                self.selected()
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(if primary {
                oklch(0.585, 0.21, 274.)
            } else {
                self.t.control_track
            })
            .press_fill(if primary {
                oklch(0.47, 0.21, 274.)
            } else {
                self.t.control_off
            })
            .on_press(action);
        let icon = match key {
            "open" | "choose" => FOLDER,
            "refresh" => "M20 10A8 8 0 1 0 19 17M20 4V10H14",
            "export" => "M4 12V21H20V12M12 15V2M7 7L12 2L17 7",
            "trace" => "M3 7H16Q22 7 22 12Q22 17 16 17H6M7 13L3 17L7 21",
            "impact" => {
                "M4 12H16M11 12Q11 5 17 5M11 12Q11 19 17 19M17 3H21V7H17ZM17 17H21V21H17ZM3 10H7V14H3Z"
            }
            "tree" => {
                if label == "Tree" {
                    TREE
                } else {
                    GRAPH
                }
            }
            "domains" => symbol(Kind::Domain),
            "source" => "M13 4H20V11M20 4L10 14M9 5H4V20H19V15",
            _ => "",
        };
        if !icon.is_empty() {
            button = button.child(glyph(icon, 15., color));
        }
        button.child(
            text(label)
                .font(TextStyle::new(
                    12.5,
                    if active || primary { 600. } else { 500. },
                ))
                .color(color),
        )
    }
}
