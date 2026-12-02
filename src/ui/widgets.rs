//! Small building blocks shared by the UI sections.

use super::theme::{color, radius, space};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon,
        button::{Button, ButtonVariants},
    },
    *,
};

/// A neutral icon-only button with a tooltip (which should name the shortcut).
pub fn icon_button(id: impl Into<ElementId>, icon: IconName, tooltip: impl Into<SharedString>) -> Button {
    Button::new(id)
        .ghost()
        .icon(Icon::new(icon))
        .tooltip(tooltip)
}

/// A thin vertical rule separating toolbar groups.
pub fn divider() -> Div {
    div()
        .w(px(1.0))
        .h(px(20.0))
        .mx(px(space::XS))
        .bg(rgb(color::CHROME_BORDER))
}

/// A keyboard key, as shown in the shortcuts list.
pub fn key_chip(text: &str) -> Div {
    div()
        .px(px(space::SM))
        .py(px(2.0))
        .rounded(px(radius::SM))
        .bg(rgb(color::SURFACE))
        .border_1()
        .border_color(rgb(color::CHROME_BORDER))
        .text_xs()
        .text_color(rgb(color::TEXT))
        .child(text.to_string())
}

/// A small uppercase-free section label.
pub fn caption(text: impl Into<SharedString>) -> Div {
    div()
        .text_xs()
        .text_color(rgb(color::TEXT_MUTED))
        .child(text.into())
}
