//! The left sidebar: page thumbnails or the document outline. It has the title
//! bar's color, so the two frame the pages without a line. Its right edge drags
//! to resize it.

use gpui::{prelude::*, *};

use super::document_view::paint_layers;
use super::list_stop::step;
use super::scrollbar::{ScrollTarget, scrollbar};
use crate::family::focus::control;
use crate::family::kit::{icon, mono, one_line, segment, segments};
use crate::theme::{self, fs, r, round, size};
use crate::viewer::{
    PdfViewer, SidebarTab,
    layout::{THUMB_GAP, THUMB_NUMBER_GAP, THUMB_NUMBER_H, THUMB_PAD, THUMB_SIDE_INSET},
    rendering::{Fraction, Place},
};

/// The outline's rows, and the space around and inside them.
const ROW_H: f32 = 30.;
const ROW_GAP: f32 = 2.;
const ROW_PAD: f32 = 10.;
const LIST_PAD: f32 = 10.;
/// A thumbnail's corners.
const THUMB_RADIUS: f32 = 3.;

impl PdfViewer {
    pub(crate) fn render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .w(px(self.frame.sidebar))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            // A press in the sidebar gives the keys back to the pages, so the
            // arrows page on after clicking a thumbnail.
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.focus_handle.focus(window, cx)))
            .child(self.render_sidebar_tabs(cx))
            .child(match self.sidebar_tab {
                SidebarTab::Thumbnails => self.render_thumbnails(cx).into_any_element(),
                SidebarTab::Outline => self.render_outline(cx).into_any_element(),
            })
            .child(self.render_resize_handle(cx))
    }

    fn render_sidebar_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.sidebar_tab;
        let tab = |id: &'static str, name: &'static str, which: SidebarTab| {
            segment(id, name, which == current)
                .flex_1()
                .on_click(cx.listener(move |this, _, _, cx| this.set_sidebar_tab(which, cx)))
        };
        div().flex_none().h(px(size::HEADER_H)).px(px(10.)).flex().items_center().child(
            segments()
                .flex_1()
                .child(tab("tab-pages", "Pages", SidebarTab::Thumbnails))
                .child(tab("tab-outline", "Outline", SidebarTab::Outline)),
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

        let top_spacer = self.thumb_y_offset(first);
        let bottom_spacer = self.thumb_y_offset(n) - self.thumb_y_offset(last + 1);
        // Always one that is drawn, or the keys would have nowhere to be.
        let stop = self.thumb_stop.at.unwrap_or(self.current_page).clamp(first, last);

        let cards = (first..=last).map(|i| {
            let img_h = self.thumb_image_height(doc, i);
            let is_current = i == self.current_page;
            let matches = if self.search_open { self.search.count_on(i) } else { 0 };
            let image = self.cache.thumbs.get(&i).map(|(_, image)| (image.clone(), Place::Scaled(Fraction::PAGE)));
            let card = div().id(("thumb", i));
            let card = if i == stop {
                control(card, |s| s.border_2().border_color(theme::accent()).pt(px(THUMB_PAD - 2.)))
                    .track_focus(&self.thumb_stop.focus)
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                        if let Some(page) = step(&event.keystroke, i, n, false) {
                            cx.stop_propagation();
                            this.thumb_stop.at = Some(page);
                            this.reveal_thumbnail(page);
                            cx.notify();
                        }
                    }))
            } else {
                card
            };

            card.w_full()
                .h(px(self.thumb_card_height(doc, i)))
                .mb(px(THUMB_GAP))
                .pt(px(THUMB_PAD))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(THUMB_NUMBER_GAP))
                .rounded(r(round::CARD))
                .map(|el| match is_current {
                    true => el.bg(theme::active()),
                    false => el.hover(|s| s.bg(theme::hover())).active(|s| s.bg(theme::active())),
                })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| this.go_to_page(i, window, cx)))
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .w(px(thumb_w))
                        .h(px(img_h))
                        .rounded(r(THUMB_RADIUS))
                        .bg(rgb(paper))
                        .shadow(theme::small_page_shadow())
                        .when_some(image, |el, image| el.child(paint_layers(vec![image], THUMB_RADIUS, cx))),
                )
                .child(page_number(i, is_current, matches))
        });

        let dragging = self.scroll_drag.is_some_and(|d| d.target == ScrollTarget::Thumbs);
        div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(
                list.px(px(THUMB_SIDE_INSET))
                    .pb(px(8.))
                    .child(div().h(px(top_spacer)))
                    .children(cards)
                    .child(div().h(px(bottom_spacer))),
            )
            .children(scrollbar(&self.thumb_scroll_handle, ScrollTarget::Thumbs, Axis::Vertical, false, dragging, cx))
    }

    fn render_outline(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        const STEP: f32 = ROW_H + ROW_GAP;
        let current = self.current_outline_index();
        let count = self.doc.as_ref().and_then(|d| d.outline.as_ref()).map_or(0, Vec::len);
        self.follow_outline(current, count, STEP);
        let empty = |text: &'static str| {
            div().flex_1().flex().justify_center().px(px(20.)).pt(px(56.)).text_center().text_color(theme::text_faint()).child(text)
        };
        let Some(doc) = &self.doc else { return empty("").into_any_element() };
        let outline = match &doc.outline {
            Some(outline) if outline.is_empty() => {
                return empty("This document has no outline").into_any_element();
            }
            Some(outline) => outline,
            // Not read yet, which takes a moment at most.
            None => return empty("").into_any_element(),
        };
        // Chapters stand out from the sections in them.
        let nested = outline.iter().any(|item| item.depth > 0);
        // Only the rows that can be seen are there: some books have thousands.
        let top = -f32::from(self.outline_scroll_handle.offset().y);
        let first = ((top / STEP).floor().max(0.) as usize).min(outline.len());
        let last = (((top + self.frame.window.1) / STEP).ceil().max(0.) as usize).min(outline.len());

        let items = (first..last).map(|i| {
            let item = &outline[i];
            let is_current = current == Some(i);
            let page = item.page_index;
            let indent = item.depth as f32 * 14.;
            let row = div().id(("outline", i));
            let row = if page.is_some() {
                control(row, move |s| {
                    let (left, right) = (px(ROW_PAD + indent - 2.), px(ROW_PAD - 2.));
                    s.border_2().border_color(theme::accent()).pl(left).pr(right)
                })
            } else {
                row
            };
            row.absolute()
                .top(px(i as f32 * STEP))
                .left_0()
                .right_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(ROW_H))
                .pr(px(ROW_PAD))
                .pl(px(ROW_PAD + indent))
                .rounded(r(round::ROW))
                .text_color(if is_current || (nested && item.depth == 0) { theme::text() } else { theme::text_muted() })
                .when(is_current || (nested && item.depth == 0), |el| el.font_weight(FontWeight::MEDIUM))
                .when(is_current, |el| el.bg(theme::active()))
                .when(!is_current, |el| el.hover(|s| s.bg(theme::hover()).text_color(theme::text())))
                .when(page.is_some(), |el| el.cursor_pointer().active(|s| s.bg(theme::active())))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(p) = page {
                        this.go_to_page(p, window, cx);
                    }
                }))
                .child(one_line(item.title.clone()).flex_1())
                .when_some(page, |el, p| {
                    el.child(
                        mono(11.)
                            .flex_none()
                            .text_color(if is_current { theme::accent() } else { theme::text_faint() })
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
                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                    .px(px(LIST_PAD))
                    .pb(px(LIST_PAD))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .h(px(outline.len() as f32 * STEP - ROW_GAP))
                            .children(items),
                    ),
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

/// Under a thumbnail: its page's number, on the accent for the page being read,
/// and how often what is looked for is on it.
fn page_number(index: usize, current: bool, matches: usize) -> Div {
    let number = mono(11.)
        .h_full()
        .px(px(7.))
        .flex()
        .items_center()
        .rounded(r(round::CHIP))
        .map(|d| match current {
            true => d.bg(theme::accent()).text_color(theme::on_accent()),
            false => d.text_color(theme::text_faint()),
        })
        .child((index + 1).to_string());
    div().flex_none().h(fs(THUMB_NUMBER_H)).flex().items_center().child(number).when(matches > 0, |d| {
        d.child(
            mono(11.)
                .pl(px(4.))
                .pr(px(7.))
                .flex()
                .items_center()
                .gap(px(3.))
                .text_color(theme::text_muted())
                .child(icon("search", 11., theme::text_muted()))
                .child(matches.to_string()),
        )
    })
}
