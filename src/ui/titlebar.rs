//! The title bar: brand mark, file name and details (or the tabs, see
//! [`super::tabs`]), Open and the shortcuts list, and the window controls
//! where the system doesn't draw them.

use gpui::{prelude::*, *};

use super::widgets::{brand_mark, icon_button, mono_beside_text, path_tip, tip};
use crate::theme::{self, size};
use crate::viewer::PdfViewer;
use crate::viewer::document::format_bytes;
use crate::viewer::keys::keys;

impl PdfViewer {
    pub(crate) fn render_titlebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Who draws the window controls:
        // - Windows: we do, as hit-test areas the OS treats as native caption buttons.
        // - macOS: the system, as traffic lights over our bar (leave room on the left).
        // - Linux: the window manager when it can; otherwise (GNOME on Wayland) we
        //   draw the buttons and start window moves ourselves.
        let mac = cfg!(target_os = "macos");
        let own_buttons = cfg!(windows)
            || (cfg!(target_os = "linux") && matches!(window.window_decorations(), Decorations::Client { .. }));
        let manual_controls = !cfg!(windows) && own_buttons;

        let caption = |id: &'static str, icon: &'static str, area: WindowControlArea, close: bool| {
            div()
                .id(id)
                .group(id)
                .flex()
                .items_center()
                .justify_center()
                .w(px(46.))
                .h_full()
                .occlude()
                .window_control_area(area)
                .hover(move |s| if close { s.bg(theme::danger()) } else { s.bg(theme::hover()) })
                .when(manual_controls, |d| {
                    d.on_click(move |_, window, _| match area {
                        WindowControlArea::Min => window.minimize_window(),
                        WindowControlArea::Max => window.zoom_window(),
                        WindowControlArea::Close => window.remove_window(),
                        WindowControlArea::Drag => {}
                    })
                })
                .child(
                    svg()
                        .path(format!("icons/{icon}.svg"))
                        .size(px(16.))
                        .text_color(theme::text_muted())
                        .group_hover(id, move |s| s.text_color(if close { gpui::white() } else { theme::text() })),
                )
        };

        div()
            .id("titlebar")
            .flex_none()
            .h(px(size::TITLEBAR_H))
            .flex()
            .items_center()
            .bg(theme::chrome())
            .border_b_1()
            .border_color(theme::border())
            .window_control_area(WindowControlArea::Drag)
            .when(mac, |d| {
                d.on_click(|event, window, _| {
                    if event.click_count() == 2 {
                        window.titlebar_double_click();
                    }
                })
            })
            .when(manual_controls, |d| {
                d.on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                    .on_mouse_down(MouseButton::Right, |event, window, _| window.show_window_menu(event.position))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .pl(px(if mac { 80. } else { 12. }))
                    .min_w_0()
                    .flex_1()
                    .child(brand_mark())
                    .map(|d| {
                        if self.tabs.len() > 1 {
                            d.child(self.render_tab_strip(window, cx))
                        } else {
                            d.child(self.render_name(window, cx))
                                .when_some(self.details(), |d, details| d.child(render_details(details)))
                        }
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .pr(px(8.))
                    .when_some(crate::family::panel::update_button(&self.family, cx), |d, button| {
                        d.child(div().mr(px(6.)).child(button))
                    })
                    .child(
                        icon_button("tb-open", "folder", false, true)
                            .occlude()
                            .tooltip(tip("Open a PDF", Some(&keys("Ctrl O"))))
                            .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx))),
                    )
                    .child(
                        icon_button("tb-help", "keyboard", self.shortcuts_open(), true)
                            .occlude()
                            .tooltip(tip("Keyboard shortcuts", Some("?")))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_shortcuts(cx))),
                    )
                    .child(
                        icon_button("tb-settings", "settings", self.settings_open(), true)
                            .occlude()
                            .tooltip(tip("Theme and updates", Some(&keys("Ctrl ,"))))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_settings(cx))),
                    ),
            )
            .when(own_buttons, |d| {
                d.child(
                    div()
                        .flex()
                        .h_full()
                        .child(caption("cap-min", "win-min", WindowControlArea::Min, false))
                        .child(caption(
                            "cap-max",
                            if window.is_maximized() { "win-restore" } else { "win-max" },
                            WindowControlArea::Max,
                            false,
                        ))
                        .child(caption("cap-close", "win-close", WindowControlArea::Close, true)),
                )
            })
    }

    /// The lone tab: its file name, which drags like a tab.
    fn render_name(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (name, path) = match &self.doc {
            Some(doc) => (SharedString::from(doc.file_name()), Some(doc.path.display().to_string())),
            None => (SharedString::from("No document open"), None),
        };
        let name = div()
            .id("file-name")
            .min_w_0()
            .truncate()
            .text_color(if path.is_some() { theme::text() } else { theme::text_faint() })
            .child(name)
            // The full path, for telling apart files with the same name.
            .when_some(path, |d, path| d.occlude().tooltip(path_tip(path)));
        self.tab_draggable(name, self.active_tab, window, cx)
    }

    /// "214 pages  ·  2.4 MB  ·  Locked"
    fn details(&self) -> Option<String> {
        let doc = self.doc.as_ref()?;
        let pages = doc.page_count();
        let mut parts = vec![format!("{pages} {}", if pages == 1 { "page" } else { "pages" })];
        if doc.bytes > 0 {
            parts.push(format_bytes(doc.bytes));
        }
        if doc.password.is_some() {
            parts.push("Locked".into());
        }
        Some(parts.join("  ·  "))
    }
}

/// Page count and file size, in mono after the name.
fn render_details(details: String) -> impl IntoElement {
    mono_beside_text(11.5).flex_none().text_color(theme::text_faint()).child(details)
}
