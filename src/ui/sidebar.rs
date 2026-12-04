//! The left sidebar: page thumbnails or the document outline, with a drag
//! handle on its right edge to resize it.

use gpui::{prelude::*, *};

use super::scrollbar::{ScrollTarget, scrollbar};
use super::widgets::label;
use crate::theme::{self, MONO_FONT, size};
use crate::viewer::{
    PdfViewer, SidebarTab,
    layout::{THUMB_GAP, THUMB_PAD, THUMB_SIDE_INSET},
};

impl PdfViewer {
    pub(crate) fn render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .w(px(self.sidebar_width))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(theme::chrome())
            .border_r_1()
            .border_color(theme::border())
            // A press in the sidebar gives the keys back to the pages, so the
            // arrows page on after clicking a thumbnail.
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, _| this.focus_handle.focus(window)))
            .child(self.render_sidebar_tabs(cx))
            .child(match self.sidebar_tab {
                SidebarTab::Thumbnails => self.render_thumbnails(cx).into_any_element(),
                SidebarTab::Outline => self.render_outline(cx).into_any_element(),
            })
            .child(self.render_resize_handle(cx))
    }

    /// Pages / Outline as small tracked labels; the current tab is marked by an
    /// accent rule under it.
    fn render_sidebar_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.sidebar_tab;
        let tab = |id: &'static str, name: &'static str, which: SidebarTab| {
            let active = which == current;
            div()
                .id(id)
                .h_full()
                .flex()
                .items_center()
                .px(px(12.))
                .border_b_1()
                .border_color(if active { theme::accent() } else { gpui::transparent_black() })
                .text_color(if active { theme::text() } else { theme::text_muted() })
                .when(!active, |el| {
                    el.cursor_pointer().hover(|s| s.text_color(theme::text())).active(|s| s.bg(theme::active()))
                })
                .on_click(cx.listener(move |this, _, _, cx| this.set_sidebar_tab(which, cx)))
                .child(label(name))
        };
        div()
            .flex_none()
            .h(px(size::HEADER_H))
            .flex()
            .border_b_1()
            .border_color(theme::border())
            .child(tab("tab-pages", "Pages", SidebarTab::Thumbnails))
            .child(tab("tab-outline", "Outline", SidebarTab::Outline))
    }

    fn render_thumbnails(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let list = div()
            .id("thumbnail-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.thumb_scroll_handle)
            .on_scroll_wheel(cx.listener(|_, _, _, cx| cx.notify()));

        let Some(doc) = &self.doc else {
            return div().flex_1().min_h_0().child(list);
        };
        let n = doc.page_count();
        let (first, last) = self.visible_thumb_range();
        let thumb_w = self.thumb_width();
        let paper = self.tone.paper_rgb();

        let top_spacer: f32 = (0..first).map(|i| self.thumb_card_height(doc, i) + THUMB_GAP).sum();
        let bottom_spacer: f32 = ((last + 1)..n).map(|i| self.thumb_card_height(doc, i) + THUMB_GAP).sum();

        let cards = (first..=last).map(|i| {
            let img_h = self.thumb_image_height(doc, i);
            let is_current = i == self.current_page;
            let matches = if self.search_open { self.matches_per_page.get(&i).copied().unwrap_or(0) } else { 0 };
            let image = self.thumb_cache.get(&i).cloned();

            div()
                .id(("thumb", i))
                .w_full()
                .h(px(img_h + THUMB_PAD * 2.0))
                .mb(px(THUMB_GAP))
                .p(px(THUMB_PAD - 2.0))
                .rounded(px(2.))
                .border_2()
                .border_color(if is_current { theme::accent() } else { gpui::transparent_black() })
                .when(is_current, |el| el.bg(theme::accent_subtle()))
                .when(!is_current, |el| el.hover(|s| s.bg(theme::hover())).active(|s| s.bg(theme::active())))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| this.jump_to_page(i, window, cx)))
                .child(
                    div()
                        .relative()
                        .w(px(thumb_w))
                        .h(px(img_h))
                        .mx_auto()
                        .overflow_hidden()
                        .bg(rgb(paper))
                        .when_some(image, |el, image| el.child(img(image).size_full()))
                        // Page number, bottom-right.
                        .child(
                            div()
                                .absolute()
                                .bottom(px(4.))
                                .right(px(4.))
                                .px(px(5.))
                                .rounded(px(2.))
                                .font_family(MONO_FONT)
                                .text_size(px(11.))
                                .when(is_current, |el| el.bg(theme::accent()).text_color(theme::on_accent()))
                                .when(!is_current, |el| el.bg(theme::scrim()).text_color(theme::text()))
                                .child((i + 1).to_string()),
                        )
                        // Search hits on this page, top-right: a magnifier and the
                        // count, so it can't be read as a second page number.
                        .when(matches > 0, |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .top(px(4.))
                                    .right(px(4.))
                                    .pl(px(3.))
                                    .pr(px(5.))
                                    .flex()
                                    .items_center()
                                    .gap(px(3.))
                                    .rounded(px(2.))
                                    .bg(theme::scrim())
                                    .font_family(MONO_FONT)
                                    .text_size(px(11.))
                                    .text_color(theme::accent())
                                    .child(svg().path("icons/search.svg").size(px(11.)).text_color(theme::accent()))
                                    .child(matches.to_string()),
                            )
                        }),
                )
        });

        let dragging = self.scroll_drag.is_some_and(|d| d.target == ScrollTarget::Thumbs);
        div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(
                list.px(px(THUMB_SIDE_INSET - 2.0))
                    .py(px(8.))
                    .child(div().h(px(top_spacer)))
                    .children(cards)
                    .child(div().h(px(bottom_spacer))),
            )
            .children(scrollbar(&self.thumb_scroll_handle, ScrollTarget::Thumbs, Axis::Vertical, false, dragging, cx))
    }

    fn render_outline(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = |text: &'static str| div().flex_1().p(px(12.)).text_color(theme::text_faint()).child(text);
        let Some(doc) = &self.doc else {
            return empty("Open a PDF to see its outline.").into_any_element();
        };
        if doc.outline.is_empty() {
            return empty("This document has no outline.").into_any_element();
        }
        let current = self.current_outline_index();

        let items = doc.outline.iter().enumerate().map(|(i, item)| {
            let is_current = current == Some(i);
            let page = item.page_index;
            div()
                .id(("outline", i))
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(26.))
                .pr(px(8.))
                .pl(px(8. + item.depth as f32 * 16.))
                .rounded(px(2.))
                .text_color(if is_current { theme::accent() } else { theme::text_muted() })
                .when(is_current, |el| el.bg(theme::accent_subtle()))
                .when(!is_current, |el| el.hover(|s| s.bg(theme::hover()).text_color(theme::text())))
                .when(page.is_some(), |el| el.cursor_pointer().active(|s| s.bg(theme::active())))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(p) = page {
                        this.jump_to_page(p, window, cx);
                    }
                }))
                .child(div().flex_1().min_w_0().truncate().child(item.title.clone()))
                .when_some(page, |el, p| {
                    el.child(
                        div()
                            .flex_none()
                            .font_family(MONO_FONT)
                            .text_size(px(11.))
                            .text_color(theme::text_faint())
                            .child((p + 1).to_string()),
                    )
                })
        });

        let dragging = self.scroll_drag.is_some_and(|d| d.target == ScrollTarget::Outline);
        div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(
                div()
                    .id("outline-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.outline_scroll_handle)
                    .on_scroll_wheel(cx.listener(|_, _, _, cx| cx.notify()))
                    .p(px(4.))
                    .flex()
                    .flex_col()
                    .children(items),
            )
            .children(scrollbar(&self.outline_scroll_handle, ScrollTarget::Outline, Axis::Vertical, false, dragging, cx))
            .into_any_element()
    }

    fn render_resize_handle(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("sidebar-resize")
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(-3.0))
            .w(px(6.0))
            .cursor_col_resize()
            .when(self.resizing_sidebar, |el| el.bg(theme::accent_subtle()))
            .hover(|s| s.bg(theme::accent_subtle()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.resizing_sidebar = true;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }
}
