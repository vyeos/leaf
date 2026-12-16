//! The scrollable page area: only pages near the viewport are built, each
//! placed absolutely from the precomputed [`Layout`].

use super::scrollbar::{ScrollTarget, scrollbar};
use crate::{
    family::kit,
    pdf::{NormRect, PageTone},
    theme,
    viewer::{Layout, PdfViewer},
};
use gpui::{prelude::*, *};

/// How strongly Ctrl + wheel zooms per pixel of scroll.
const WHEEL_ZOOM_RATE: f32 = 0.003;
/// Paper has corners: just enough to look cut, not drawn.
const PAGE_RADIUS: f32 = 3.;

impl PdfViewer {
    pub(crate) fn render_document_view(
        &mut self,
        layout: &Layout,
        visible: &[usize],
        window: &Window,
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
                    this.focus_handle.focus(window);
                    this.clear_selection(cx);
                }),
            )
            .children(pages);

        // While pages are still rendering or a search runs, the loading line
        // shows along the top; whatever is ready stays visible underneath.
        let working = self.search_pending || visible.iter().any(|&i| !self.has_sharp_page(i));
        let max = self.scroll_handle.max_offset();
        let both = f32::from(max.width) >= 1. && f32::from(max.height) >= 1.;
        let dragging = |axis| self.scroll_drag.is_some_and(|d| d.target == ScrollTarget::Pages && d.axis == axis);
        let (drag_v, drag_h) = (dragging(Axis::Vertical), dragging(Axis::Horizontal));
        // The reading area holds keyboard focus and the `Reader` key context; the
        // find bar sits outside it, so keys typed there stay in the find box.
        let pages_area = div()
            .id("reader")
            .track_focus(&self.focus_handle)
            .when(!self.dialog_open(), |d| d.key_context("Reader"))
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                div()
                    .id("page-scroll")
                    .size_full()
                    .overflow_scroll()
                    .track_scroll(&self.scroll_handle)
                    .on_scroll_wheel(cx.listener(|_, _, _, cx| cx.notify()))
                    .child(content),
            )
            .children(scrollbar(&self.scroll_handle, ScrollTarget::Pages, Axis::Vertical, both, drag_v, cx))
            .children(scrollbar(&self.scroll_handle, ScrollTarget::Pages, Axis::Horizontal, both, drag_h, cx))
            // Ctrl + wheel zoom. Registered in the capture phase so the scroll
            // area never sees the event and doesn't scroll at the same time.
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let view = view.clone();
                        window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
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
            );

        div()
            .size_full()
            .flex()
            .flex_col()
            .when(self.frame.find && !self.frame.islands && !self.frame.fullscreen, |d| {
                d.child(self.render_find_row(window, cx))
            })
            .child(pages_area.bg(theme::stage()).when(working, |d| d.child(kit::loading_line())))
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
        let dark_paper = self.tone == PageTone::Dark;
        let skeleton = theme::skeleton(dark_paper);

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
            .rounded(theme::r(PAGE_RADIUS))
            .shadow(vec![
                BoxShadow {
                    color: theme::page_shadow(),
                    offset: point(px(0.0), px(6.0)),
                    blur_radius: px(24.0),
                    spread_radius: px(-6.0),
                },
                BoxShadow {
                    color: theme::page_shadow().opacity(0.6),
                    offset: point(px(0.0), px(1.0)),
                    blur_radius: px(3.0),
                    spread_radius: px(0.0),
                },
            ])
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.focus_handle.focus(window);
                    this.begin_selection(i, event.position, event.click_count, cx);
                    cx.stop_propagation();
                }),
            )
            .child(match image {
                Some(image) => img(image).size_full().rounded(theme::r(PAGE_RADIUS)).into_any_element(),
                None => page_skeleton(i, w, skeleton).into_any_element(),
            })
            .children(
                matches
                    .into_iter()
                    .map(move |(r, active)| {
                        overlay_rect(r, w, h, if active { theme::match_active(dark_paper) } else { theme::match_bg() })
                            .when(active, |el| {
                                el.border_1().border_color(theme::match_active_edge(dark_paper))
                            })
                    }),
            )
            .children(
                selection
                    .into_iter()
                    .map(move |r| overlay_rect(r, w, h, theme::selection())),
            )
            .into_any_element()
    }
}

/// Stand-in for a page still being rendered: a heading bar and a few text
/// lines shaped like a page, gently pulsing so it reads as "on its way".
fn page_skeleton(i: usize, page_w: f32, fill: Hsla) -> impl IntoElement {
    // Margins and bar heights scale with the page so it looks right at any zoom.
    let unit = (page_w / 60.0).max(2.0);
    // Uneven line lengths, varied per page so neighbours don't look stamped.
    const WIDTHS: [f32; 9] = [0.92, 0.97, 0.88, 0.95, 0.62, 0.94, 0.9, 0.97, 0.71];
    let bar = |frac: f32, h: f32| {
        div()
            .w(relative(frac))
            .h(px(h))
            .rounded(px(2.))
            .bg(fill)
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(unit * 1.4))
        .p(px(unit * 6.0))
        .child(bar(0.48, unit * 2.6).mb(px(unit * 2.0)))
        .children((0..WIDTHS.len()).map(move |k| bar(WIDTHS[(k + i) % WIDTHS.len()], unit)))
        .with_animation(
            ("page-skeleton", i),
            Animation::new(std::time::Duration::from_millis(1400))
                .repeat()
                .with_easing(pulsating_between(0.45, 1.0)),
            |el, t| el.opacity(t),
        )
}

fn overlay_rect(rect: NormRect, page_w: f32, page_h: f32, fill: Hsla) -> Div {
    div()
        .absolute()
        .left(px(rect.left * page_w - 1.0))
        .top(px(rect.top * page_h - 1.0))
        .w(px((rect.width * page_w).max(2.0) + 2.0))
        .h(px((rect.height * page_h).max(2.0) + 2.0))
        .rounded(px(2.))
        .bg(fill)
}
