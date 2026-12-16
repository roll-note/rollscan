//! The window's colours: the darkroom greys of `brand/tokens.css`, neutral so that nothing
//! beside a picture tints it, a step darker towards the picture, and one accent, blue: the
//! main action, what is picked, progress and focus.
use std::rc::Rc;

use gpui_kit::base::Selectable as _;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeConfig};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const DARKROOM: &str = include_str!("theme.json");

/// Around the picture: a step darker than the panels.
pub const STAGE: u32 = 0x111111;
/// Under the picture itself, where its edges show.
pub const VIEWER: u32 = 0x0a0a0a;
const ACCENT: u32 = 0x3b82f6;

fn darkroom() -> ThemeConfig {
    serde_json::from_str(DARKROOM).expect("theme.json is the app's own")
}

/// The darkroom's colours, over the components' dark theme.
pub fn init(cx: &mut App) {
    let config = Rc::new(darkroom());
    Theme::update(cx, |theme| theme.apply_config(&config));
}

/// A button picked among others (a choice, a tool, a length), tinted with the accent so
/// that what is picked reads at a glance.
pub trait Picked {
    fn picked(self, on: bool, cx: &App) -> Self;
}

impl Picked for Button {
    fn picked(self, on: bool, cx: &App) -> Self {
        let accent: Hsla = rgb(ACCENT).into();
        self.selected(on).when(on, |button| {
            button.custom(
                ButtonCustomVariant::new(cx)
                    .color(accent)
                    .foreground(cx.theme().foreground)
                    .hover(accent.opacity(0.3))
                    .active(accent.opacity(0.22)),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::{DARKROOM, darkroom};

    #[test]
    fn every_colour_of_the_theme_lands_on_a_component_colour() {
        // a misspelt key is dropped without a word, leaving the component's own colour
        let written: Value = serde_json::from_str(DARKROOM).unwrap();
        let read = serde_json::to_value(darkroom()).unwrap();
        for (key, colour) in written["colors"].as_object().unwrap() {
            assert_eq!(&read["colors"][key], colour, "{key}");
        }
    }
}
