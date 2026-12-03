//! The left sidebar: page thumbnails or the document outline, with a drag
//! handle on its right edge to resize it.

use super::theme::{color, radius, size, space, text};
use crate::viewer::{
    PdfViewer, SidebarTab,
    layout::{THUMB_GAP, THUMB_PAD, THUMB_SIDE_INSET},
};
use gpui_kit::{
    component::scroll::ScrollableElement,
    prelude::FluentBuilder,
    *,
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
            .bg(rgb(color::PANEL))
            .border_r_1()
            .border_color(rgb(color::BORDER))
            .child(self.render_sidebar_tabs(cx))
            .child(match self.sidebar_tab {
                SidebarTab::Thumbnails => self.render_thumbnails(cx).into_any_element(),
                SidebarTab::Outline => self.render_outline(cx).into_any_element(),
            })
            .child(self.render_resize_handle(cx))
    }

    /// Zed's `TabBar`: every tab is boxed by `border`; the active one drops
    /// its bottom edge so it opens into the panel below, and the empty rest
    /// of the bar keeps the bottom rule.
    fn render_sidebar_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.sidebar_tab;
        let tab = |id: &'static str, label: &'static str, which: SidebarTab| {
            let active = which == current;
            div()
                .id(id)
                .h_full()
                .flex()
                .items_center()
                .px(px(space::BASE12))
                .border_r_1()
                .border_color(rgb(color::BORDER))
                .text_size(px(text::DEFAULT))
                .when(active, |el| el.text_color(rgb(color::TEXT)))
                .when(!active, |el| {
                    el.border_b_1()
                        .text_color(rgb(color::TEXT_MUTED))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(color::ELEMENT_HOVER)).text_color(rgb(color::TEXT)))
                        .active(|s| s.bg(rgb(color::ELEMENT_ACTIVE)))
                })
                .on_click(cx.listener(move |this, _, _, cx| this.set_sidebar_tab(which, cx)))
                .child(label)
        };
        div()
            .flex_none()
            .h(px(size::TAB_BAR_H))
            .flex()
            .bg(rgb(color::PANEL))
            .child(tab("tab-pages", "Pages", SidebarTab::Thumbnails))
            .child(tab("tab-outline", "Outline", SidebarTab::Outline))
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .border_b_1()
                    .border_color(rgb(color::BORDER)),
            )
    }

    fn render_thumbnails(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let list = div()
            .id("thumbnail-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.thumb_scroll_handle)
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()));

        let Some(doc) = &self.doc else {
            return div().flex_1().min_h_0().child(list);
        };
        let n = doc.page_count();
        let (first, last) = self.visible_thumb_range();
        let thumb_w = self.thumb_width();
        let paper = self.tone.paper_rgb();

        let top_spacer: f32 = (0..first)
            .map(|i| self.thumb_card_height(doc, i) + THUMB_GAP)
            .sum();
        let bottom_spacer: f32 = ((last + 1)..n)
            .map(|i| self.thumb_card_height(doc, i) + THUMB_GAP)
            .sum();

        let cards = (first..=last).map(|i| {
            let img_h = self.thumb_image_height(doc, i);
            let is_current = i == self.current_page;
            let matches = if self.search_open {
                self.matches_per_page.get(&i).copied().unwrap_or(0)
            } else {
                0
            };
            let image = self.thumb_cache.get(&i).cloned();

            div()
                .id(("thumb", i))
                .w_full()
                .h(px(img_h + THUMB_PAD * 2.0))
                .mb(px(THUMB_GAP))
                .p(px(THUMB_PAD - 2.0))
                .rounded(px(radius::SM))
                .border_2()
                .border_color(if is_current {
                    rgb(color::ACCENT).into()
                } else {
                    rgba(0x00000000)
                })
                .when(is_current, |el| el.bg(rgb(color::ELEMENT_SELECTED)))
                .when(!is_current, |el| {
                    el.hover(|s| s.bg(rgb(color::ELEMENT_HOVER)))
                        .active(|s| s.bg(rgb(color::ELEMENT_ACTIVE)))
                })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| this.jump_to_page(i, window, cx)))
                .child(
                    div()
                        .relative()
                        .w(px(thumb_w))
                        .h(px(img_h))
                        .mx_auto()
                        .rounded(px(1.0))
                        .overflow_hidden()
                        .bg(rgb(paper))
                        .when_some(image, |el, image| el.child(img(image).size_full()))
                        // Page number pill, bottom-right.
                        .child(
                            div()
                                .absolute()
                                .bottom(px(space::BASE04))
                                .right(px(space::BASE04))
                                .px(px(6.0))
                                .rounded(px(radius::SM))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .when(is_current, |el| {
                                    el.bg(rgb(color::ACCENT)).text_color(rgb(color::EDITOR))
                                })
                                .when(!is_current, |el| {
                                    el.bg(rgba(color::PILL)).text_color(rgb(color::TEXT))
                                })
                                .child((i + 1).to_string()),
                        )
                        // Search hits on this page, top-right.
                        .when(matches > 0, |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .top(px(space::BASE04))
                                    .right(px(space::BASE04))
                                    .px(px(5.0))
                                    .rounded(px(radius::SM))
                                    .bg(rgba(color::PILL))
                                    .border_1()
                                    .border_color(rgb(color::ACCENT))
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(color::ACCENT))
                                    .child(matches.to_string()),
                            )
                        }),
                )
        });

        div().flex_1().min_h_0().relative().child(
            list.px(px(THUMB_SIDE_INSET - 2.0))
                .py(px(space::BASE08))
                .child(div().h(px(top_spacer)))
                .children(cards)
                .child(div().h(px(bottom_spacer))),
        )
        .vertical_scrollbar(&self.thumb_scroll_handle)
    }

    fn render_outline(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = |text: &'static str| {
            div()
                .flex_1()
                .p(px(space::BASE12))
                .text_size(px(text::DEFAULT))
                .text_color(rgb(color::TEXT_PLACEHOLDER))
                .child(text)
        };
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
                .gap(px(space::BASE08))
                .h(px(26.0))
                .pr(px(space::BASE08))
                .pl(px(space::BASE08 + item.depth as f32 * 16.0))
                .rounded(px(radius::SM))
                .text_size(px(text::DEFAULT))
                .text_color(rgb(if is_current { color::TEXT } else { color::TEXT_MUTED }))
                .when(is_current, |el| el.bg(rgb(color::ELEMENT_SELECTED)))
                .hover(|s| s.bg(rgb(color::ELEMENT_HOVER)).text_color(rgb(color::TEXT)))
                .when(page.is_some(), |el| {
                    el.cursor_pointer().active(|s| s.bg(rgb(color::ELEMENT_ACTIVE)))
                })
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
                            .text_size(px(text::SMALL))
                            .text_color(rgb(color::TEXT_PLACEHOLDER))
                            .child((p + 1).to_string()),
                    )
                })
        });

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
                    .p(px(space::BASE04))
                    .flex()
                    .flex_col()
                    .children(items),
            )
            .vertical_scrollbar(&self.outline_scroll_handle)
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
            .when(self.resizing_sidebar, |el| el.bg(rgba(color::ACCENT_SOFT)))
            .hover(|s| s.bg(rgba(color::ACCENT_SOFT)))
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
