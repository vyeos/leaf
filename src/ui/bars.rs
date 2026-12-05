//! The control bar along the bottom: the sidebar, page navigation and find on
//! the left, what is selected in the middle, and the view controls (zoom,
//! page layout and tone, more, full screen) on the right.
//!
//! Each control appears once. Less frequent actions (copy, save, properties)
//! live in the More menu so the bar stays quiet. Menus open upwards.

use gpui::{prelude::*, *};

use super::menu::{self, popover};
use super::widgets::{divider, icon_button, tip};
use crate::pdf::PageTone;
use crate::theme::{self, MONO_FONT, size};
use crate::viewer::keys::keys;
use crate::viewer::zoom::ZOOM_PRESETS;
use crate::viewer::{MenuKind, PdfViewer, ViewMode, ZoomMode};

/// Space between buttons inside a group.
const GROUP_GAP: f32 = 2.;

impl PdfViewer {
    pub(crate) fn render_control_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_doc = self.has_document();
        let selection = self.selected_text().map(|text| {
            let n = text.chars().count();
            format!("{n} {} selected", if n == 1 { "character" } else { "characters" })
        });
        div()
            .id("control-bar")
            .h(px(size::CONTROL_BAR_H))
            .w_full()
            .flex_none()
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(12.))
            .bg(theme::chrome())
            .border_t_1()
            .border_color(theme::border())
            .child(self.render_page_group(has_doc, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .justify_center()
                    .font_family(MONO_FONT)
                    .text_size(px(11.5))
                    .text_color(theme::text_faint())
                    .truncate()
                    .children(selection),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(GROUP_GAP))
                    .child(self.render_zoom_group(has_doc, cx))
                    .child(divider())
                    .child(self.render_view_menu(has_doc, cx))
                    .child(self.render_more_menu(has_doc, cx))
                    .child(
                        icon_button("fullscreen", if window.is_fullscreen() { "fullscreen-exit" } else { "fullscreen" }, false, true)
                            .tooltip(tip(if window.is_fullscreen() { "Exit full screen" } else { "Full screen" }, Some("F")))
                            .on_click(|_, window, _| window.toggle_fullscreen()),
                    ),
            )
    }

    fn render_page_group(&self, has_doc: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.page_count();
        let at_start = self.current_page == 0;
        let at_end = count == 0 || self.current_page + 1 >= count;

        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(GROUP_GAP))
            .child(
                icon_button("toggle-sidebar", "sidebar", has_doc && self.sidebar_open, has_doc)
                    .tooltip(tip("Sidebar", Some(&keys("Ctrl B"))))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
            )
            .child(divider())
            .child(
                icon_button("prev-page", "prev", false, has_doc && !at_start)
                    .tooltip(tip("Previous page", Some("Left")))
                    .on_click(cx.listener(|this, _, window, cx| this.change_page(-1, window, cx))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(4.))
                    .font_family(MONO_FONT)
                    .text_size(px(12.))
                    .child(
                        div()
                            .w(px(52.))
                            .h(px(26.))
                            .when(!has_doc, |d| d.opacity(0.35))
                            .child(self.page_input.clone()),
                    )
                    .child(
                        div()
                            .min_w(px(40.))
                            .text_color(theme::text_faint())
                            .child(if has_doc { format!("/ {count}") } else { "/ –".into() }),
                    ),
            )
            .child(
                icon_button("next-page", "next", false, has_doc && !at_end)
                    .tooltip(tip("Next page", Some("Right")))
                    .on_click(cx.listener(|this, _, window, cx| this.change_page(1, window, cx))),
            )
            .child(divider())
            .child(
                icon_button("find", "search", self.search_open, has_doc)
                    .tooltip(tip("Find", Some(&keys("Ctrl F"))))
                    .when(has_doc, |d| {
                        d.on_click(cx.listener(|this, _, window, cx| {
                            if this.search_open {
                                this.close_find(window, cx);
                            } else {
                                this.open_find(window, cx);
                            }
                        }))
                    }),
            )
    }

    fn render_zoom_group(&self, has_doc: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.open_menu == Some(MenuKind::Zoom);
        div()
            .flex()
            .items_center()
            .gap(px(GROUP_GAP))
            .child(
                icon_button("zoom-out", "zoom-out", false, has_doc)
                    .tooltip(tip("Zoom out", Some(&keys("Ctrl -"))))
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_step(-1, cx))),
            )
            .child(
                div()
                    .relative()
                    .child(
                        div()
                            .id("zoom-menu")
                            .h(px(30.))
                            .min_w(px(60.))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(3.))
                            .font_family(MONO_FONT)
                            .text_size(px(12.))
                            .text_color(if open { theme::accent() } else { theme::text_muted() })
                            .when(open, |d| d.bg(theme::active()))
                            .when(has_doc, |d| {
                                d.cursor_pointer()
                                    .hover(|s| s.bg(theme::hover()).text_color(theme::text()))
                                    .when(!open, |d| d.tooltip(tip(format!("Zoom: {}", self.zoom_mode.label()), None)))
                                    .on_click(cx.listener(|this, _, _, cx| this.toggle_menu(MenuKind::Zoom, cx)))
                            })
                            .when(!has_doc, |d| d.opacity(0.35))
                            .child(format!("{:.0}%", self.zoom * 100.0)),
                    )
                    .when(open, |d| d.child(popover(Corner::TopRight, Corner::BottomRight, self.render_zoom_menu(cx)))),
            )
            .child(
                icon_button("zoom-in", "zoom-in", false, has_doc)
                    .tooltip(tip("Zoom in", Some(&keys("Ctrl ="))))
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_step(1, cx))),
            )
    }

    fn render_zoom_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mode = self.zoom_mode;
        let zoom = self.zoom;
        let item = |id: &'static str, text: &'static str, target: ZoomMode, key: &str, cx: &mut Context<Self>| {
            menu::row(id, text, mode == target, true, Some(keys(key))).on_click(cx.listener(move |this, _, _, cx| {
                this.set_zoom_mode(target, cx);
                this.close_menu(cx);
            }))
        };
        let mut panel = menu::panel("zoom-menu-panel")
            .child(item("z-fit-width", "Fit width", ZoomMode::FitWidth, "Ctrl 2", cx))
            .child(item("z-fit-page", "Fit page", ZoomMode::FitPage, "Ctrl 0", cx))
            .child(item("z-actual", "Actual size", ZoomMode::Custom(1.0), "Ctrl 1", cx))
            .child(menu::separator());
        for (i, preset) in ZOOM_PRESETS.into_iter().enumerate() {
            let checked = matches!(mode, ZoomMode::Custom(_)) && (zoom - preset).abs() < 0.005;
            panel = panel.child(
                menu::row(("z-preset", i), format!("{:.0}%", preset * 100.0), checked, true, None).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.set_zoom_mode(ZoomMode::Custom(preset), cx);
                        this.close_menu(cx);
                    },
                )),
            );
        }
        panel
    }

    /// One menu for how pages are shown: layout and reading tone.
    fn render_view_menu(&self, has_doc: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.open_menu == Some(MenuKind::View);
        let (mode, tone) = (self.view_mode, self.tone);
        div()
            .relative()
            .child(
                icon_button("view-menu", "view", open, has_doc)
                    .when(open, |d| d.bg(theme::active()))
                    .when(!open, |d| d.tooltip(tip(format!("View: {} · {}", mode.label(), tone.label()), None)))
                    .when(has_doc, |d| d.on_click(cx.listener(|this, _, _, cx| this.toggle_menu(MenuKind::View, cx)))),
            )
            .when(open, |d| {
                let layouts: Vec<_> = ViewMode::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(i, m)| {
                        menu::row(("v-mode", i), m.label(), mode == m, true, None).on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.set_view_mode(m, window, cx);
                                this.close_menu(cx);
                            },
                        ))
                    })
                    .collect();
                let tones: Vec<_> = PageTone::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(i, t)| {
                        menu::row(("v-tone", i), t.label(), tone == t, true, None).on_click(cx.listener(move |this, _, _, cx| {
                            this.set_tone(t, cx);
                            this.close_menu(cx);
                        }))
                    })
                    .collect();
                let panel = menu::panel("view-menu-panel")
                    .child(menu::heading("Page layout"))
                    .children(layouts)
                    .child(menu::separator())
                    .child(menu::heading("Reading tone"))
                    .children(tones);
                d.child(popover(Corner::TopRight, Corner::BottomRight, panel))
            })
    }

    fn render_more_menu(&self, has_doc: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.open_menu == Some(MenuKind::More);
        let has_selection = self.has_selection();
        div()
            .relative()
            .child(
                icon_button("more", "more", open, true)
                    .when(open, |d| d.bg(theme::active()))
                    .when(!open, |d| d.tooltip(tip("More", None)))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_menu(MenuKind::More, cx))),
            )
            .when(open, |d| {
                type Act = fn(&mut PdfViewer, &mut Window, &mut Context<PdfViewer>);
                let action = |id: &'static str, text: &'static str, enabled: bool, key: Option<String>, f: Act, cx: &mut Context<Self>| {
                    menu::row(id, text, false, enabled, key).when(enabled, |r| {
                        r.on_click(cx.listener(move |this, _, window, cx| {
                            this.close_menu(cx);
                            f(this, window, cx);
                        }))
                    })
                };
                let panel = menu::panel("more-menu-panel")
                    .child(action("m-copy", "Copy selection", has_selection, Some(keys("Ctrl C")), |v, w, cx| v.copy_selection(w, cx), cx))
                    .child(action("m-copy-page", "Copy page text", has_doc, None, |v, w, cx| v.copy_page_text(w, cx), cx))
                    .child(menu::separator())
                    .child(action("m-save", "Save a copy…", has_doc, None, |v, w, cx| v.save_copy(w, cx), cx))
                    .child(action("m-props", "Document properties", has_doc, None, |v, _, cx| v.show_properties(cx), cx));
                d.child(popover(Corner::TopRight, Corner::BottomRight, panel))
            })
    }
}
