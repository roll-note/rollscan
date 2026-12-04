//! The alerts the window pops up: something went wrong, or needs doing first. At the
//! bottom centre of the window, where the eye goes after a click, rather than in a corner,
//! and edged in the colour of what they say.
use gpui_kit::component::notification::{Notification, NotificationType};
use gpui_kit::component::{ActiveTheme as _, Theme, WindowExt as _};
use gpui_kit::*;

/// How wide an alert is, a line of the picture's messages included.
pub const WIDTH: f32 = 480.0;

/// Where alerts go, for the whole app.
pub fn init(cx: &mut App) {
    let settings = &mut Theme::global_mut(cx).notification;
    settings.placement = Anchor::BottomCenter;
    settings.width = px(WIDTH);
    settings.margins.bottom = px(24.);
}

/// The colour an alert of a kind is edged with: the theme's own for it.
pub fn colour(kind: NotificationType, cx: &App) -> Hsla {
    let theme = cx.theme();
    match kind {
        NotificationType::Info => theme.info,
        NotificationType::Success => theme.success,
        NotificationType::Warning => theme.warning,
        NotificationType::Error => theme.danger,
    }
}

fn push(kind: NotificationType, text: SharedString, window: &mut Window, cx: &mut App) {
    let edge = colour(kind, cx);
    let alert = Notification::from((kind, text))
        .border_2()
        .border_color(edge);
    window.push_notification(alert, cx);
}

/// Something went wrong.
pub fn error(text: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    push(NotificationType::Error, text.into(), window, cx);
}

/// Something needs doing first.
pub fn warning(text: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    push(NotificationType::Warning, text.into(), window, cx);
}
