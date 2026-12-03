//! Small building blocks shared by the UI sections, modelled on Zed's `ui`
//! crate: `IconButton`, `KeyBinding`, `Divider` and `ListSubHeader`.

use super::theme::{color, radius, space, text};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Sizable,
        button::{Button, ButtonVariants},
    },
    *,
};

/// Zed's `IconButton`: ghost, compact, with a small muted icon and a tooltip
/// (which should name the shortcut).
pub fn icon_button(id: impl Into<ElementId>, icon: IconName, tooltip: impl Into<SharedString>) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .icon(Icon::new(icon).small().text_color(rgb(color::TEXT_MUTED)))
        .tooltip(tooltip)
}

/// Zed's vertical `Divider` between toolbar groups.
pub fn divider() -> Div {
    div()
        .w(px(1.0))
        .h(px(16.0))
        .mx(px(space::BASE04))
        .bg(rgb(color::BORDER_VARIANT))
}

/// One key of a Zed `KeyBinding`.
pub fn key_chip(key: &str) -> Div {
    div()
        .h(px(18.0))
        .min_w(px(18.0))
        .px(px(space::BASE04))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(radius::SM))
        .bg(rgb(color::ELEMENT))
        .border_1()
        .border_color(rgb(color::BORDER_VARIANT))
        .text_size(px(text::SMALL))
        .text_color(rgb(color::TEXT_MUTED))
        .child(key.to_string())
}

/// A whole shortcut, e.g. `Ctrl+O`, as a row of key chips. Alternatives
/// separated by " / " are shown side by side.
pub fn key_binding(combo: &str) -> Div {
    let mut row = div().flex().items_center().gap(px(space::BASE02));
    for (n, alt) in combo.split(" / ").enumerate() {
        if n > 0 {
            row = row.child(
                div()
                    .px(px(space::BASE02))
                    .text_size(px(text::SMALL))
                    .text_color(rgb(color::TEXT_PLACEHOLDER))
                    .child("/"),
            );
        }
        // "Ctrl+=" is two keys; "Ctrl+wheel" and "F1 or ?" read better whole.
        let keys: Vec<&str> = if alt.contains(' ') {
            vec![alt]
        } else {
            alt.split('+').filter(|k| !k.is_empty()).collect()
        };
        row = row.children(keys.into_iter().map(key_chip));
    }
    row
}

/// Zed's `ListSubHeader`: a small muted label heading a group of rows.
pub fn caption(label: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(text::SMALL))
        .text_color(rgb(color::TEXT_PLACEHOLDER))
        .child(label.into())
}
