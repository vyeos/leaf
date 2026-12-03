//! The top bar, in three zones:
//! file (left) · page navigation (centre) · zoom, view and tools (right).
//!
//! Each control appears once. Less frequent actions (page layout, reading
//! mode, copy, save, properties) live in the two menus on the right so the bar
//! stays quiet.

use super::{
    theme::{color, size, space, text},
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

/// Space between buttons inside a group.
const GROUP_GAP: f32 = space::BASE04;

impl PdfViewer {
    pub(crate) fn render_toolbar(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_doc = self.has_document();
        div()
            .id("toolbar")
            .h(px(size::TOOLBAR_H))
            .w_full()
            .flex_none()
            .px(px(space::BASE08))
            .flex()
            .items_center()
            .gap(px(space::BASE16))
            .bg(rgb(color::BACKGROUND))
            .border_b_1()
            .border_color(rgb(color::BORDER))
            .child(self.render_file_group(cx))
            .child(self.render_page_group(has_doc, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(GROUP_GAP))
                    .child(self.render_zoom_group(has_doc, cx))
                    .child(divider().mx(px(space::BASE08)))
                    .child(self.render_view_menu(has_doc, cx))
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
            .gap(px(GROUP_GAP))
            .child(
                icon_button("toggle-sidebar", IconName::PanelLeft, keys("Sidebar (Ctrl+B)"))
                    .selected(self.sidebar_open)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
            )
            .child(
                icon_button("open", IconName::FolderOpen, keys("Open a PDF (Ctrl+O)"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx))),
            )
            .child(
                div()
                    .id("file-name")
                    .min_w_0()
                    .ml(px(space::BASE08))
                    .text_size(px(text::DEFAULT))
                    .text_color(rgb(if self.has_document() {
                        color::TEXT
                    } else {
                        color::TEXT_PLACEHOLDER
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
            .gap(px(GROUP_GAP))
            .child(
                icon_button("prev-page", IconName::ChevronLeft, "Previous page (←)")
                    .disabled(!has_doc || at_start)
                    .on_click(cx.listener(|this, _, window, cx| this.change_page(-1, window, cx))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::BASE08))
                    .px(px(space::BASE04))
                    .child(
                        div().w(px(52.0)).child(
                            Input::new(&self.page_input)
                                .small()
                                .disabled(!has_doc)
                                .aria_label("Page number"),
                        ),
                    )
                    .child(
                        div()
                            .min_w(px(36.0))
                            .text_size(px(text::SMALL))
                            .text_color(rgb(color::TEXT_MUTED))
                            .child(if has_doc { format!("of {count}") } else { "of –".into() }),
                    ),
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
            .gap(px(GROUP_GAP))
            .child(
                icon_button("zoom-out", IconName::ZoomOut, keys("Zoom out (Ctrl+−)"))
                    .disabled(!has_doc)
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_step(-1, cx))),
            )
            .child(
                Button::new("zoom-menu")
                    .ghost()
                    .label(zoom_label)
                    .disabled(!has_doc)
                    .min_w(px(60.0))
                    .tooltip(format!("Zoom: {}", self.zoom_mode.label()))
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

    /// One menu for how pages are shown: layout and reading mode.
    fn render_view_menu(&self, has_doc: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();

        icon_button(
            "view-menu",
            IconName::BookOpen,
            format!("View: {} · {}", self.view_mode.label(), self.tone.label()),
        )
        .disabled(!has_doc)
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
            let Some((mode, tone)) = view.upgrade().map(|v| {
                let v = v.read(cx);
                (v.view_mode, v.tone)
            }) else {
                return menu;
            };
            let menu = ViewMode::ALL.into_iter().fold(menu.label("Page layout"), |menu, m| {
                let view = view.clone();
                menu.item(
                    PopupMenuItem::new(m.label())
                        .checked(mode == m)
                        .on_click(move |_, window, cx| {
                            _ = view.update(cx, |v, cx| v.set_view_mode(m, window, cx));
                        }),
                )
            });
            PageTone::ALL
                .into_iter()
                .fold(menu.separator().label("Reading mode"), |menu, t| {
                    let view = view.clone();
                    menu.item(
                        PopupMenuItem::new(t.label())
                            .checked(tone == t)
                            .on_click(move |_, _, cx| {
                                _ = view.update(cx, |v, cx| v.set_tone(t, cx));
                            }),
                    )
                })
        })
    }

    fn render_tools_group(&self, has_doc: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();

        div()
            .flex()
            .items_center()
            .gap(px(GROUP_GAP))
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
                icon_button("more", IconName::Ellipsis, "More")
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                        let (has_doc, has_selection) = view
                            .upgrade()
                            .map(|v| {
                                let v = v.read(cx);
                                (v.has_document(), v.has_selection())
                            })
                            .unwrap_or_default();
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
                        menu.item(action(
                            &keys("Copy selection    Ctrl+C"),
                            IconName::Copy,
                            has_selection,
                            |v, w, cx| v.copy_selection(w, cx),
                        ))
                        .item(action("Copy page text", IconName::FileText, has_doc, |v, w, cx| {
                            v.copy_page_text(w, cx)
                        }))
                        .separator()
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
