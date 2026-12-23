//! The left sidebar: page thumbnails or the document outline, with a drag
//! handle on its right edge to resize it.

use gpui::{prelude::*, *};

use super::document_view::paint_layers;
use super::list_stop::step;
use super::scrollbar::{ScrollTarget, scrollbar};
use super::text::{Face, cut_to_width};
use crate::family::focus::control;
use crate::family::kit::{icon, mono, segment, segments};
use crate::theme::{self, fs, r, size};
use crate::viewer::{
    PdfViewer, SidebarTab,
    layout::{THUMB_GAP, THUMB_PAD, THUMB_SIDE_INSET},
    rendering::{Fraction, Place},
};

/// The outline's rows, and the space around and inside them.
const ROW_H: f32 = 32.;
const ROW_GAP: f32 = 2.;
const ROW_PAD: f32 = 10.;
const LIST_PAD: f32 = 10.;

impl PdfViewer {
    pub(crate) fn render_sidebar(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .w(px(self.frame.sidebar))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(theme::border())
            // A press in the sidebar gives the keys back to the pages, so the
            // arrows page on after clicking a thumbnail.
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.focus_handle.focus(window, cx)))
            .child(self.render_sidebar_tabs(cx))
            .child(match self.sidebar_tab {
                SidebarTab::Thumbnails => self.render_thumbnails(cx).into_any_element(),
                SidebarTab::Outline => self.render_outline(window, cx).into_any_element(),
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
                // The accent is the current page's: the ring is told from it by the text's color.
                control(card, |s| s.border_color(theme::text()).bg(theme::active()))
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

            card
                .w_full()
                .h(px(img_h + THUMB_PAD * 2.0))
                .mb(px(THUMB_GAP))
                .p(px(THUMB_PAD - 2.0))
                .rounded(r(10.))
                .border_2()
                .border_color(if is_current { theme::accent() } else { gpui::transparent_black() })
                .when(!is_current, |el| el.hover(|s| s.bg(theme::hover())).active(|s| s.bg(theme::active())))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| this.go_to_page(i, window, cx)))
                .child(
                    div()
                        .relative()
                        .w(px(thumb_w))
                        .h(px(img_h))
                        .mx_auto()
                        .rounded(r(5.))
                        .bg(rgb(paper))
                        .when_some(image, |el, image| el.child(paint_layers(vec![image], 5., cx)))
                        // Page number, bottom-right.
                        .child(
                            mono(11.)
                                .absolute()
                                .bottom(px(5.))
                                .right(px(5.))
                                .px(px(6.))
                                .rounded(r(5.))
                                .map(|el| {
                                    if is_current {
                                        el.bg(theme::accent()).text_color(theme::on_accent())
                                    } else {
                                        el.bg(theme::badge()).text_color(gpui::white())
                                    }
                                })
                                .child((i + 1).to_string()),
                        )
                        // Search hits on this page, top-right: a magnifier and the
                        // count, so it can't be read as a second page number.
                        .when(matches > 0, |el| {
                            el.child(
                                mono(11.)
                                    .absolute()
                                    .top(px(5.))
                                    .right(px(5.))
                                    .pl(px(4.))
                                    .pr(px(6.))
                                    .flex()
                                    .items_center()
                                    .gap(px(3.))
                                    .rounded(r(5.))
                                    .bg(theme::badge())
                                    .text_color(gpui::white())
                                    .child(icon("search", 11., gpui::white()))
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
                    .pb(px(8.))
                    .child(div().h(px(top_spacer)))
                    .children(cards)
                    .child(div().h(px(bottom_spacer))),
            )
            .children(scrollbar(&self.thumb_scroll_handle, ScrollTarget::Thumbs, Axis::Vertical, false, dragging, cx))
    }

    fn render_outline(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = |text: &'static str| div().flex_1().px(px(14.)).py(px(8.)).text_color(theme::text_faint()).child(text);
        let Some(doc) = &self.doc else {
            return empty("Open a PDF to see its outline.").into_any_element();
        };
        let outline = match &doc.outline {
            Some(outline) if outline.is_empty() => {
                return empty("This document has no outline.").into_any_element();
            }
            Some(outline) => outline,
            // Not read yet, which takes a moment at most.
            None => return empty("").into_any_element(),
        };
        let current = self.current_outline_index();
        // Only the rows that can be seen are there: some books have thousands.
        const STEP: f32 = ROW_H + ROW_GAP;
        let top = -f32::from(self.outline_scroll_handle.offset().y);
        let first = ((top / STEP).floor().max(0.) as usize).min(outline.len());
        let last = (((top + self.frame.window.1) / STEP).ceil().max(0.) as usize).min(outline.len());

        let items = (first..last).map(|i| {
            let item = &outline[i];
            let is_current = current == Some(i);
            let page = item.page_index;
            let indent = item.depth as f32 * 14.;
            let number_w = page.map_or(0., |p| 8. + (p + 1).to_string().len() as f32 * f32::from(fs(11.)) * 0.6);
            let weight = if is_current { FontWeight::MEDIUM } else { FontWeight::NORMAL };
            let width = self.frame.sidebar - 1. - LIST_PAD * 2. - ROW_PAD * 2. - indent - number_w;
            let title = cut_to_width(window, &item.title, &Face::ui(weight), width);
            let row = div().id(("outline", i));
            let row = if page.is_some() {
                control(row, move |s| {
                    let (left, right) = (px(ROW_PAD + indent - 2.), px(ROW_PAD - 2.));
                    s.border_2().border_color(theme::accent()).pl(left).pr(right)
                })
            } else {
                row
            };
            row
                .absolute()
                .top(px(i as f32 * STEP))
                .left_0()
                .right_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(ROW_H))
                .pr(px(ROW_PAD))
                .pl(px(ROW_PAD + indent))
                .rounded(r(9.))
                .text_color(if is_current { theme::text() } else { theme::text_muted() })
                .when(is_current, |el| el.bg(theme::active()).font_weight(FontWeight::MEDIUM))
                .when(!is_current, |el| el.hover(|s| s.bg(theme::hover()).text_color(theme::text())))
                .when(page.is_some(), |el| el.cursor_pointer().active(|s| s.bg(theme::active())))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(p) = page {
                        this.go_to_page(p, window, cx);
                    }
                }))
                .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().child(title))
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
