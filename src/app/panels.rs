//! The panels around the picture in Scan and Convert, as a photo editor has them: the two
//! side panels and the strip under the picture, each dragged bigger or smaller by its
//! inner edge and hidden or shown on its own (or the two sides together with Tab), how
//! each was left kept between runs in `window.json`.
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{Map, Value, json};

use super::prefs;
use super::theme::Picked as _;
use super::tips::Tip as _;

actions!(
    panels,
    [ToggleSides, ToggleAll, ToggleLeft, ToggleRight, ToggleStrip]
);

/// The keys of both views: Tab for the two sides, Shift+Tab for every panel, and one
/// key for each, as Lightroom has them.
pub fn init(cx: &mut App) {
    for context in ["Scan && !Input", "Convert && !Input"] {
        let keys = Some(context);
        cx.bind_keys([
            KeyBinding::new("tab", ToggleSides, keys),
            KeyBinding::new("shift-tab", ToggleAll, keys),
            KeyBinding::new("f7", ToggleLeft, keys),
            KeyBinding::new("f8", ToggleRight, keys),
            KeyBinding::new("f6", ToggleStrip, keys),
        ]);
    }
}

/// The narrowest and the widest a side panel is dragged to.
pub const MIN: f32 = 240.;
pub const MAX: f32 = 520.;
/// The lowest and the highest the strip under the picture is dragged to.
pub const STRIP_MIN: f32 = 110.;
pub const STRIP_MAX: f32 = 380.;

/// The size the panel `key` was left at, else `default`, kept within `min..max`.
pub fn size(key: &str, default: f32, min: f32, max: f32) -> f32 {
    prefs::get("panels")
        .and_then(|panels| panels.get(key)?.as_f64())
        .map_or(default, |w| (w as f32).clamp(min, max))
}

/// The size the panel `key` was dragged to, kept for the next run.
pub fn keep(key: &str, size: Pixels) {
    let mut panels = match prefs::get("panels") {
        Some(Value::Object(panels)) => panels,
        _ => Map::new(),
    };
    panels.insert(key.into(), json!(f32::from(size).round()));
    prefs::set("panels", Value::Object(panels));
}

/// One panel, or the sides together, or all three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Sides,
    All,
    Left,
    Right,
    Strip,
}

/// Which of a view's panels are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub left: bool,
    pub right: bool,
    pub strip: bool,
}

impl Default for Shown {
    fn default() -> Self {
        Shown {
            left: true,
            right: true,
            strip: true,
        }
    }
}

impl Shown {
    /// As `view`'s panels were left, all shown at first.
    pub fn of(view: &str) -> Shown {
        let kept = prefs::get("panels_shown").and_then(|all| all.get(view).cloned());
        let get = |key: &str| kept.as_ref().and_then(|k| k.get(key)?.as_bool());
        Shown {
            left: get("left").unwrap_or(true),
            right: get("right").unwrap_or(true),
            strip: get("strip").unwrap_or(true),
        }
    }

    /// `which` hidden, or shown again. The sides together, or all three, are hidden
    /// while any of them shows, and all shown again once none does.
    pub fn toggled(self, which: Which) -> Shown {
        let Shown { left, right, strip } = self;
        match which {
            Which::Left => Shown {
                left: !left,
                ..self
            },
            Which::Right => Shown {
                right: !right,
                ..self
            },
            Which::Strip => Shown {
                strip: !strip,
                ..self
            },
            Which::Sides => {
                let show = !(left || right);
                Shown {
                    left: show,
                    right: show,
                    strip,
                }
            }
            Which::All => {
                let show = !(left || right || strip);
                Shown {
                    left: show,
                    right: show,
                    strip: show,
                }
            }
        }
    }

    /// `which` toggled, and kept for `view`'s next run.
    pub fn toggle(&mut self, which: Which, view: &str) {
        *self = self.toggled(which);
        let mut all = match prefs::get("panels_shown") {
            Some(Value::Object(all)) => all,
            _ => Map::new(),
        };
        all.insert(
            view.into(),
            json!({ "left": self.left, "right": self.right, "strip": self.strip }),
        );
        prefs::set("panels_shown", Value::Object(all));
    }
}

/// The three buttons of a toolbar that show and hide the left panel, the strip and the
/// right panel, lit while shown; `left` and `right` say what those panels hold.
pub fn toggles<V: 'static>(
    shown: Shown,
    (left, right): (&'static str, &'static str),
    context: &'static str,
    cx: &Context<V>,
    toggle: fn(&mut V, Which, &mut Context<V>),
) -> Div {
    let button =
        |id: &'static str, icon: IconName, on: bool, what: String, action: &dyn Action, which| {
            Button::new(id)
                .ghost()
                .small()
                .icon(icon)
                .accessibility_label(what.clone())
                .picked(on, cx)
                .tip_keys(what, action, context)
                .on_click(cx.listener(move |view, _, _, cx| toggle(view, which, cx)))
        };
    let say = |on: bool, what: &str| format!("{} {what}", if on { "Hide" } else { "Show" });
    h_flex()
        .flex_none()
        .gap_0p5()
        .child(button(
            "toggle-left",
            IconName::PanelLeft,
            shown.left,
            say(shown.left, left),
            &ToggleLeft,
            Which::Left,
        ))
        .child(button(
            "toggle-strip",
            IconName::PanelBottom,
            shown.strip,
            say(shown.strip, "the strip under the picture"),
            &ToggleStrip,
            Which::Strip,
        ))
        .child(button(
            "toggle-right",
            IconName::PanelRight,
            shown.right,
            say(shown.right, right),
            &ToggleRight,
            Which::Right,
        ))
}

/// The handle along the window's edge by a panel, as Lightroom has them: a click hides
/// the panel, and the handle stays to bring it back. `what` says what the panel holds.
pub fn edge<V: 'static>(
    which: Which,
    shown: bool,
    what: &'static str,
    context: &'static str,
    cx: &Context<V>,
    toggle: fn(&mut V, Which, &mut Context<V>),
) -> Stateful<Div> {
    let theme = cx.theme();
    let (id, icon, action): (&str, IconName, &dyn Action) = match (which, shown) {
        (Which::Left, true) => ("edge-left", IconName::ChevronLeft, &ToggleLeft),
        (Which::Left, false) => ("edge-left", IconName::ChevronRight, &ToggleLeft),
        (Which::Right, true) => ("edge-right", IconName::ChevronRight, &ToggleRight),
        (Which::Right, false) => ("edge-right", IconName::ChevronLeft, &ToggleRight),
        (_, true) => ("edge-strip", IconName::ChevronDown, &ToggleStrip),
        (_, false) => ("edge-strip", IconName::ChevronUp, &ToggleStrip),
    };
    let across = which == Which::Strip;
    let tip = format!("{} {what}", if shown { "Hide" } else { "Show" });
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .map(|bar| {
            if across {
                bar.h(px(EDGE)).w_full().border_t_1()
            } else {
                bar.w(px(EDGE)).h_full()
            }
        })
        .when(which == Which::Left, |bar| bar.border_r_1())
        .when(which == Which::Right, |bar| bar.border_l_1())
        .border_color(theme.border)
        .bg(theme.title_bar)
        .text_color(theme.muted_foreground)
        .cursor_pointer()
        .hover(|bar| bar.bg(theme.secondary).text_color(theme.foreground))
        // a tab in the middle of the bar, so that it reads as something to click
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme.radius)
                .bg(theme.secondary)
                .map(|tab| {
                    if across {
                        tab.w(px(56.)).h(px(EDGE - 4.))
                    } else {
                        tab.h(px(56.)).w(px(EDGE - 4.))
                    }
                })
                .child(Icon::new(icon).small()),
        )
        .tip_keys(tip, action, context)
        .on_click(cx.listener(move |view, _, _, cx| toggle(view, which, cx)))
}

/// How thick the handles along the window's edges are.
const EDGE: f32 = 18.;

#[cfg(test)]
mod tests {
    use super::{Shown, Which};

    fn shown(left: bool, right: bool, strip: bool) -> Shown {
        Shown { left, right, strip }
    }

    #[test]
    fn each_panel_toggles_on_its_own() {
        let all = Shown::default();
        assert_eq!(all.toggled(Which::Left), shown(false, true, true));
        assert_eq!(all.toggled(Which::Right), shown(true, false, true));
        assert_eq!(all.toggled(Which::Strip), shown(true, true, false));
    }

    #[test]
    fn the_sides_together_hide_while_one_shows_and_come_back_together() {
        // one side hidden already: Tab hides the other, the strip stays as it was
        let one = shown(false, true, false);
        assert_eq!(one.toggled(Which::Sides), shown(false, false, false));
        assert_eq!(
            shown(false, false, true).toggled(Which::Sides),
            shown(true, true, true)
        );
        // every panel together
        assert_eq!(one.toggled(Which::All), shown(false, false, false));
        assert_eq!(
            shown(false, false, false).toggled(Which::All),
            Shown::default()
        );
    }
}
