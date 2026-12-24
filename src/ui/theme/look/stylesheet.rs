// SPDX-License-Identifier: MIT

//! Expands the pixel themes' stylesheet for one look, size and set of colors.

use super::{Look, ThemeLook};

const TEMPLATE: &str = include_str!("pixel.css");
/// Bundled faces for the scripts the pixel font lacks.
const EIGHT_BIT_STACK: &str = "\"CozetteVector\", \"Source Sans 3\", \"JetBrains Mono\", monospace";
/// The two sides of an outline, which icon-only buttons have around them.
const OUTLINE_PX: f64 = 4.0;
const TICK_SQUARES: usize = 8;

impl Look {
    /// The distance from one dot of a dotted line to the next.
    fn step(self) -> &'static str {
        match self {
            Self::Pixel => "6px",
            Self::EightBit => "4px",
        }
    }

    /// An outline outside a box: with its corners missing for Pixel, square for 8-bit.
    fn outline(self, color: &str) -> String {
        match self {
            Self::Pixel => {
                format!("0 -2px {color}, 0 2px {color}, -2px 0 {color}, 2px 0 {color}")
            }
            Self::EightBit => format!("0 0 0 2px {color}"),
        }
    }

    /// The same outline and its filling inside a box that has no room around it.
    fn selected_inside(self) -> &'static str {
        match self {
            Self::Pixel => {
                "background-color: transparent; \
                 background-image: linear-gradient(@strata_accent, @strata_accent), linear-gradient(@strata_accent, @strata_accent), linear-gradient(@strata_accent, @strata_accent), linear-gradient(@strata_accent, @strata_accent), linear-gradient(@strata_selection, @strata_selection); \
                 background-size: calc(100% - 4px) 2px, calc(100% - 4px) 2px, 2px calc(100% - 4px), 2px calc(100% - 4px), calc(100% - 4px) calc(100% - 4px); \
                 background-position: 50% 0, 50% 100%, 0 50%, 100% 50%, 50% 50%; \
                 background-repeat: no-repeat"
            }
            Self::EightBit => {
                "background-color: @strata_selection; box-shadow: inset 0 0 0 2px @strata_accent"
            }
        }
    }

    /// GTK shifts an image that repeats on one axis by the padding of the other, so
    /// the dots repeat inside the gradient instead.
    fn dotted(self, edges: &[Edge]) -> String {
        let step = self.step();
        let list = |value: &dyn Fn(&Edge) -> String| {
            edges.iter().map(value).collect::<Vec<_>>().join(", ")
        };
        let images = list(&|edge| {
            let direction = if edge.horizontal { "right" } else { "bottom" };
            format!(
                "repeating-linear-gradient(to {direction}, @strata_border 0px, @strata_border 2px, transparent 2px, transparent {step})"
            )
        });
        let sizes = list(&|edge| {
            if edge.horizontal {
                "100% 2px"
            } else {
                "2px 100%"
            }
            .to_owned()
        });
        let positions = list(&|edge| edge.position.to_owned());
        format!(
            "background-image: {images}; background-size: {sizes}; background-repeat: no-repeat; background-position: {positions}"
        )
    }
}

struct Edge {
    horizontal: bool,
    position: &'static str,
}

const TOP: Edge = Edge {
    horizontal: true,
    position: "0 0",
};
const BOTTOM: Edge = Edge {
    horizontal: true,
    position: "0 100%",
};
const LEFT: Edge = Edge {
    horizontal: false,
    position: "0 0",
};
const RIGHT: Edge = Edge {
    horizontal: false,
    position: "100% 0",
};

impl ThemeLook {
    /// `control_px` is the size of an icon-only button in the bars of a window, and
    /// `toolbar_px` of one in its row of tools.
    pub(in crate::ui::theme) fn stylesheet(
        &self,
        text_px: f64,
        control_px: f64,
        toolbar_px: f64,
    ) -> String {
        let look = self.kind;
        let mut css = TEMPLATE.to_owned();
        for (name, color) in [
            ("line", "@strata_border"),
            ("text", "@strata_text"),
            ("accent", "@strata_accent"),
            ("danger", "@strata_danger"),
            ("raised", "@strata_raised"),
        ] {
            css = css.replace(&format!("$outline-{name}"), &look.outline(color));
        }
        for (name, edges) in [
            ("$dotted-top", &[TOP][..]),
            ("$dotted-bottom", &[BOTTOM]),
            ("$dotted-left", &[LEFT]),
            ("$dotted-right", &[RIGHT]),
            ("$dotted-edges", &[TOP, BOTTOM, LEFT, RIGHT]),
        ] {
            css = css.replace(name, &look.dotted(edges));
        }
        let tick = |color: &str| {
            vec![format!("linear-gradient({color}, {color})"); TICK_SQUARES].join(", ")
        };
        css = css
            .replace("$selected-inside", look.selected_inside())
            .replace("$menu-tick", &tick("@strata_text"))
            .replace("$tick", &tick("@strata_on_accent"))
            .replace("$control", &format!("{}px", control_px - OUTLINE_PX))
            .replace(
                "$toolbar-control",
                &format!("{}px", toolbar_px - OUTLINE_PX),
            );
        let text = match look {
            Look::Pixel => String::new(),
            Look::EightBit => format!(
                "* {{ font-family: {EIGHT_BIT_STACK}; font-size: {text_px}px; font-weight: 400; font-style: normal; }}\n"
            ),
        };
        format!("@define-color strata_raised {};\n{text}{css}", self.raised)
    }
}
