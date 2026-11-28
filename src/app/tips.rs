//! Tooltips kept to a narrow column: a long one wraps over a few lines instead of
//! running across the window.
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

/// The widest a tooltip grows; a longer text wraps.
const WIDTH: f32 = 280.;

/// A tooltip saying `text`.
pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |window, cx| {
        Tooltip::new(text.clone())
            .max_w(px(WIDTH))
            .build(window, cx)
    }
}

/// A tooltip saying `text`, with the key that does the same as `action`.
pub fn tip_keys(
    text: impl Into<SharedString>,
    action: &dyn Action,
    context: &'static str,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    let action = action.boxed_clone();
    move |window, cx| {
        Tooltip::new(text.clone())
            .action(action.as_ref(), Some(context))
            .max_w(px(WIDTH))
            .build(window, cx)
    }
}

/// A narrow tooltip on any element with an id: buttons, checkboxes, tabs, rows.
pub trait Tip: InteractiveElement + Sized {
    fn tip(mut self, text: impl Into<SharedString>) -> Self {
        self.interactivity().tooltip(tip(text));
        self
    }

    fn tip_keys(
        mut self,
        text: impl Into<SharedString>,
        action: &dyn Action,
        context: &'static str,
    ) -> Self {
        self.interactivity()
            .tooltip(tip_keys(text, action, context));
        self
    }
}

impl<E: InteractiveElement> Tip for E {}
