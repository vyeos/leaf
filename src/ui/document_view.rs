//! The scrollable page area: only pages near the viewport are built, each
//! placed absolutely from the precomputed [`Layout`].

use super::theme::{color, radius};
use crate::{
    pdf::NormRect,
    viewer::{Layout, PdfViewer},
};
use gpui_kit::{
    component::scroll::{ScrollableElement, ScrollbarAxis},
    prelude::FluentBuilder,
    *,
};

/// How strongly Ctrl+wheel zooms per pixel of scroll.
const WHEEL_ZOOM_RATE: f32 = 0.003;

impl PdfViewer {
    pub(crate) fn render_document_view(
        &mut self,
        layout: &Layout,
        visible: &[usize],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view = cx.entity().downgrade();

        let mut pages = Vec::with_capacity(visible.len());
        for &i in visible {
            if let Some(slot) = layout.slot(i).copied() {
                pages.push(self.render_page(i, slot.x, slot.y, slot.w, slot.h, cx));
            }
        }

        let content = div()
            .relative()
            .w(px(layout.content_w))
            .h(px(layout.content_h))
            // Clicking the empty canvas clears the selection.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.focus_handle.focus(window, cx);
                    this.clear_selection(cx);
                }),
            )
            .children(pages);

        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(rgb(color::CANVAS))
            .child(
                div()
                    .id("page-scroll")
                    .size_full()
                    .overflow_scroll()
                    .track_scroll(&self.scroll_handle)
                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                    .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                        this.zoom_at(1.0 + event.delta, event.position, cx);
                    }))
                    .child(content),
            )
            .scrollbar(&self.scroll_handle, ScrollbarAxis::Both)
            // Ctrl+wheel zoom. Registered in the capture phase so the scroll
            // area never sees the event and doesn't scroll at the same time.
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let view = view.clone();
                        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                            let ctrl = event.modifiers.control || event.modifiers.platform;
                            if phase != DispatchPhase::Capture
                                || !ctrl
                                || !bounds.contains(&event.position)
                            {
                                return;
                            }
                            cx.stop_propagation();
                            let dy: f32 = event.delta.pixel_delta(window.line_height()).y.into();
                            let factor = (dy * WHEEL_ZOOM_RATE).exp();
                            let position = event.position;
                            _ = view.update(cx, |v, cx| v.zoom_at(factor, position, cx));
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .when(self.search_open, |el| el.child(self.render_find_bar(cx)))
    }

    fn render_page(
        &self,
        i: usize,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let image = self.best_page_image(i);
        let paper = self.tone.paper_rgb();
        let placeholder_text = if paper == 0x1F1F22 { 0x6A6A72 } else { 0x9A9AA2 };

        let selection = self.selection_rects(i);
        let matches: Vec<(NormRect, bool)> = self
            .search_matches
            .iter()
            .enumerate()
            .filter(|(_, m)| self.search_open && m.page_index == i)
            .flat_map(|(idx, m)| {
                let active = self.active_match == Some(idx);
                m.rects.iter().map(move |r| (*r, active))
            })
            .collect();

        div()
            .id(("page", i))
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .bg(rgb(paper))
            .rounded(px(2.0))
            .shadow(vec![
                BoxShadow {
                    color: hsla(0.0, 0.0, 0.0, 0.35),
                    offset: point(px(0.0), px(2.0)),
                    blur_radius: px(10.0),
                    spread_radius: px(0.0),
                    inset: false,
                },
                BoxShadow {
                    color: hsla(0.0, 0.0, 0.0, 0.25),
                    offset: point(px(0.0), px(0.0)),
                    blur_radius: px(1.5),
                    spread_radius: px(0.0),
                    inset: false,
                },
            ])
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.focus_handle.focus(window, cx);
                    this.begin_selection(i, event.position, event.click_count, cx);
                    cx.stop_propagation();
                }),
            )
            .child(match image {
                Some(image) => img(image).size_full().into_any_element(),
                None => div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(rgb(placeholder_text))
                    .child(format!("Loading page {}…", i + 1))
                    .into_any_element(),
            })
            .children(
                matches
                    .into_iter()
                    .map(move |(r, active)| {
                        overlay_rect(r, w, h, if active { color::MATCH_ACTIVE } else { color::MATCH })
                            .when(active, |el| {
                                el.border_1().border_color(rgb(0xFF8A00))
                            })
                    }),
            )
            .children(
                selection
                    .into_iter()
                    .map(move |r| overlay_rect(r, w, h, color::SELECTION)),
            )
            .into_any_element()
    }

    fn render_find_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        super::find_bar::render(self, cx)
    }
}

fn overlay_rect(rect: NormRect, page_w: f32, page_h: f32, fill: u32) -> Div {
    div()
        .absolute()
        .left(px(rect.left * page_w - 1.0))
        .top(px(rect.top * page_h - 1.0))
        .w(px((rect.width * page_w).max(2.0) + 2.0))
        .h(px((rect.height * page_h).max(2.0) + 2.0))
        .rounded(px(radius::SM * 0.5))
        .bg(rgba(fill))
}
