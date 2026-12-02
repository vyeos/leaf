//! The top bar, in four groups:
//! file (left) · page navigation (centre) · view and zoom · tools (right).
//! Only "Open" uses the accent colour.

use super::{
    theme::{color, size, space},
    widgets::{divider, icon_button},
};
use crate::{
    pdf::PageTone,
    viewer::{Overlay, PdfViewer, ViewMode, ZoomMode, keyboard::keys, zoom::ZOOM_PRESETS},
};
use gpui_kit::{
    assets::IconName,
    component::{
        Disableable, Icon, Selectable, Sizable,
        button::{Button, ButtonVariants},
        input::Input,
        menu::{DropdownMenu, PopupMenuItem},
        tooltip::Tooltip,
    },
    prelude::FluentBuilder,
    *,
};

impl PdfViewer {
    pub(crate) fn render_toolbar(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_doc = self.has_document();
        div()
            .id("toolbar")
            .h(px(size::TOOLBAR_H))
            .w_full()
            .flex_none()
            .px(px(space::SM))
            .flex()
            .items_center()
            .gap(px(space::SM))
            .bg(rgb(color::CHROME))
            .border_b_1()
            .border_color(rgb(color::CHROME_BORDER))
            .child(self.render_file_group(cx))
            .child(self.render_page_group(has_doc, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(2.0))
                    .child(self.render_zoom_group(has_doc, cx))
                    .child(divider())
                    .child(self.render_view_group(has_doc, cx))
                    .child(divider())
                    .child(self.render_tools_group(has_doc, cx)),
            )
    }

    fn render_file_group(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (name, full_path) = match &self.doc {
            Some(doc) => (doc.file_name(), doc.path.display().to_string()),
            None => ("No document".to_string(), String::new()),
        };

        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(space::SM))
            .child(
                icon_button("toggle-sidebar", IconName::PanelLeft, keys("Sidebar (Ctrl+B)"))
                    .selected(self.sidebar_open)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
            )
            .child(
                Button::new("open")
                    .primary()
                    .icon(Icon::new(IconName::FolderOpen))
                    .label("Open")
                    .tooltip(keys("Open a PDF (Ctrl+O)"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx))),
            )
            .child(
                div()
                    .id("file-name")
                    .min_w_0()
                    .ml(px(space::XS))
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(if self.has_document() {
                        color::TEXT
                    } else {
                        color::TEXT_MUTED
                    }))
                    .truncate()
                    .child(name)
                    .when(!full_path.is_empty(), |el| {
                        el.tooltip(move |window, cx| Tooltip::new(full_path.clone()).build(window, cx))
                    }),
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
            .gap(px(space::XS))
            .child(
                icon_button("prev-page", IconName::ChevronLeft, "Previous page (←)")
                    .disabled(!has_doc || at_start)
                    .on_click(cx.listener(|this, _, window, cx| this.change_page(-1, window, cx))),
            )
            .child(
                div()
                    .w(px(56.0))
                    .child(
                        Input::new(&self.page_input)
                            .small()
                            .disabled(!has_doc)
                            .aria_label("Page number"),
                    ),
            )
            .child(
                div()
                    .min_w(px(36.0))
                    .text_sm()
                    .text_color(rgb(color::TEXT_SECONDARY))
                    .child(if has_doc { format!("/ {count}") } else { "/ –".into() }),
            )
            .child(
                icon_button("next-page", IconName::ChevronRight, "Next page (→)")
                    .disabled(!has_doc || at_end)
                    .on_click(cx.listener(|this, _, window, cx| this.change_page(1, window, cx))),
            )
    }

    fn render_zoom_group(&self, has_doc: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        let zoom_label = format!("{:.0}%", self.zoom * 100.0);

        div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .child(
                icon_button("zoom-out", IconName::ZoomOut, keys("Zoom out (Ctrl+−)"))
                    .disabled(!has_doc)
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_step(-1, cx))),
            )
            .child(
                Button::new("zoom-menu")
                    .ghost()
                    .label(zoom_label)
                    .dropdown_caret(true)
                    .disabled(!has_doc)
                    .min_w(px(78.0))
                    .tooltip("Zoom options")
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                        let Some(this) = view.upgrade() else {
                            return menu;
                        };
                        let (mode, zoom) = {
                            let v = this.read(cx);
                            (v.zoom_mode, v.zoom)
                        };
                        let item = |label: &str, target: ZoomMode, checked: bool| {
                            let view = view.clone();
                            PopupMenuItem::new(label.to_string())
                                .checked(checked)
                                .on_click(move |_, _, cx| {
                                    _ = view.update(cx, |v, cx| v.set_zoom_mode(target, cx));
                                })
                        };
                        let mut menu = menu
                            .item(item(&keys("Fit width    Ctrl+1"), ZoomMode::FitWidth, mode == ZoomMode::FitWidth))
                            .item(item(&keys("Fit page    Ctrl+2"), ZoomMode::FitPage, mode == ZoomMode::FitPage))
                            .item(item(
                                &keys("Actual size    Ctrl+0"),
                                ZoomMode::Custom(1.0),
                                mode == ZoomMode::Custom(1.0),
                            ))
                            .separator();
                        for preset in ZOOM_PRESETS {
                            let checked = matches!(mode, ZoomMode::Custom(_)) && (zoom - preset).abs() < 0.005;
                            menu = menu.item(item(
                                &format!("{:.0}%", preset * 100.0),
                                ZoomMode::Custom(preset),
                                checked,
                            ));
                        }
                        menu
                    }),
            )
            .child(
                icon_button("zoom-in", IconName::ZoomIn, keys("Zoom in (Ctrl+=)"))
                    .disabled(!has_doc)
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_step(1, cx))),
            )
    }

    fn render_view_group(&self, has_doc: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        let tone_view = view.clone();
        let view_icon = match self.view_mode {
            ViewMode::Continuous => IconName::Scroll,
            ViewMode::SinglePage => IconName::File,
            ViewMode::TwoPage => IconName::Columns2,
        };
        let tone_icon = match self.tone {
            PageTone::Light => IconName::Sun,
            PageTone::Dark => IconName::Moon,
            PageTone::Sepia => IconName::Coffee,
        };

        div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .child(
                Button::new("view-mode")
                    .ghost()
                    .icon(Icon::new(view_icon))
                    .disabled(!has_doc)
                    .tooltip(format!("Page layout: {}", self.view_mode.label()))
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                        let current = view.upgrade().map(|v| v.read(cx).view_mode);
                        ViewMode::ALL.into_iter().fold(menu, |menu, mode| {
                            let view = view.clone();
                            menu.item(
                                PopupMenuItem::new(mode.label())
                                    .checked(current == Some(mode))
                                    .on_click(move |_, window, cx| {
                                        _ = view.update(cx, |v, cx| v.set_view_mode(mode, window, cx));
                                    }),
                            )
                        })
                    }),
            )
            .child(
                Button::new("reading-mode")
                    .ghost()
                    .icon(Icon::new(tone_icon))
                    .tooltip(format!("Reading mode: {}", self.tone.label()))
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                        let current = tone_view.upgrade().map(|v| v.read(cx).tone);
                        PageTone::ALL.into_iter().fold(menu, |menu, tone| {
                            let view = tone_view.clone();
                            menu.item(
                                PopupMenuItem::new(tone.label())
                                    .checked(current == Some(tone))
                                    .on_click(move |_, _, cx| {
                                        _ = view.update(cx, |v, cx| v.set_tone(tone, cx));
                                    }),
                            )
                        })
                    }),
            )
    }

    fn render_tools_group(&self, has_doc: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        let has_selection = self.has_selection();

        div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .child(
                icon_button("find", IconName::Search, keys("Find (Ctrl+F)"))
                    .selected(self.search_open)
                    .disabled(!has_doc)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.search_open {
                            this.close_find(window, cx);
                        } else {
                            this.open_find(window, cx);
                        }
                    })),
            )
            .child(
                icon_button(
                    "copy",
                    IconName::Copy,
                    if has_selection {
                        keys("Copy selected text (Ctrl+C)")
                    } else {
                        keys("Copy selected text (Ctrl+C) — select text on the page first")
                    },
                )
                .disabled(!has_selection)
                .on_click(cx.listener(|this, _, window, cx| this.copy_selection(window, cx))),
            )
            .child(
                icon_button("more", IconName::Ellipsis, "More")
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                        let has_doc = view.upgrade().is_some_and(|v| v.read(cx).has_document());
                        let action = |label: &str,
                                      icon: IconName,
                                      enabled: bool,
                                      f: fn(&mut PdfViewer, &mut Window, &mut Context<PdfViewer>)| {
                            let view = view.clone();
                            PopupMenuItem::new(label.to_string())
                                .icon(Icon::new(icon))
                                .disabled(!enabled)
                                .on_click(move |_, window, cx| {
                                    _ = view.update(cx, |v, cx| f(v, window, cx));
                                })
                        };
                        menu.item(action("Copy page text", IconName::FileText, has_doc, |v, w, cx| {
                            v.copy_page_text(w, cx)
                        }))
                        .item(action("Save a copy…", IconName::Save, has_doc, |v, w, cx| {
                            v.save_copy(w, cx)
                        }))
                        .item(action("Document properties", IconName::Info, has_doc, |v, _, cx| {
                            v.show_properties(cx)
                        }))
                        .separator()
                        .item(action(&keys("Full screen    F11"), IconName::Maximize, true, |_, w, _| {
                            w.toggle_fullscreen()
                        }))
                        .item(action("Keyboard shortcuts    F1", IconName::Keyboard, true, |v, _, cx| {
                            v.overlay = Some(Overlay::Shortcuts);
                            cx.notify();
                        }))
                    }),
            )
    }
}
