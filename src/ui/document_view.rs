//! The scrollable page area: only pages near the viewport are built, each
//! placed absolutely from the precomputed [`Layout`].

use super::scrollbar::{ScrollTarget, page_beside, scrollbar};
use crate::{
    family::kit,
    pdf::{NormRect, PageTone},
    theme,
    viewer::{
        Layout, PdfViewer,
        images::GpuImage,
        layout::PageSlot,
        rendering::{Fraction, Place},
    },
};
use gpui::{prelude::*, *};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

/// How strongly Ctrl + wheel zooms per pixel of scroll.
const WHEEL_ZOOM_RATE: f32 = 0.003;
/// Paper has corners: just enough to look cut, not drawn.
const PAGE_RADIUS: f32 = 3.;
/// Most pages are drawn sooner than this, and then nothing says they weren't
/// there: a hint that flashes by is worse than none.
const PATIENCE: Duration = Duration::from_millis(150);

impl PdfViewer {
    pub(crate) fn render_document_view(
        &mut self,
        layout: &Layout,
        visible: &[usize],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view = cx.entity().downgrade();
        let blank = out_of_patience(self.blank_since, window);

        let mut pages = Vec::with_capacity(visible.len());
        for &i in visible {
            if let Some(slot) = layout.slot(i).copied() {
                pages.push(self.render_page(slot, blank, cx));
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

        // While pages are still being drawn or searched, the loading line
        // shows along the top; whatever is ready stays visible underneath.
        let working = (self.search_open && self.search.busy()) || out_of_patience(self.drawing_since, window);
        let max = self.scroll_handle.max_offset();
        let both = f32::from(max.x) >= 1. && f32::from(max.y) >= 1.;
        let dragging = |axis| self.scroll_drag.is_some_and(|d| d.target == ScrollTarget::Pages && d.axis == axis);
        let (drag_v, drag_h) = (dragging(Axis::Vertical), dragging(Axis::Horizontal));
        // The reading area holds keyboard focus and the `Reader` key context; the
        // find bar sits outside it, so keys typed there stay in the find box.
        let pages_area = div()
            .id("reader")
            .track_focus(&self.focus_handle)
            .when(self.overlay.is_none(), |d| d.key_context("Reader"))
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
                    .on_hover(cx.listener(|this, over, window, cx| {
                        this.pointer_on_pages = *over;
                        if this.find_hovered_link(window.mouse_position()) {
                            cx.notify();
                        }
                    }))
                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, event: &MouseDownEvent, window, cx| {
                            this.show_page_menu(event.position, window, cx);
                        }),
                    )
                    .child(content),
            )
            .children(
                scrollbar(&self.scroll_handle, ScrollTarget::Pages, Axis::Vertical, both, drag_v, cx)
                    .map(|bar| bar.children(self.result_marks(layout, both, cx))),
            )
            .children(scrollbar(&self.scroll_handle, ScrollTarget::Pages, Axis::Horizontal, both, drag_h, cx))
            .when(drag_v, |d| {
                d.children(page_beside(&self.scroll_handle, both, self.current_page, self.page_count()))
            })
            // Ctrl + wheel zoom. Registered in the capture phase so the scroll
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

    /// A page. `blank`: pages with nothing to show yet should say so.
    fn render_page(&self, slot: PageSlot, blank: bool, cx: &mut Context<Self>) -> AnyElement {
        let PageSlot { index: i, x, y, w, h } = slot;
        let layers = self.page_layers(&slot);
        let failed = self.cache.failed.contains(&i);
        let paper = self.tone.paper_rgb();
        let dark_paper = self.tone == PageTone::Dark;
        let skeleton = theme::skeleton(dark_paper);

        let selection = self.selection_rects(i);
        let matches = self.results_on(i);
        let on_link = self.hovered_link.as_ref().is_some_and(|(page, _)| *page == i);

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
                    inset: false,
                },
                BoxShadow {
                    color: theme::page_shadow().opacity(0.6),
                    offset: point(px(0.0), px(1.0)),
                    blur_radius: px(3.0),
                    spread_radius: px(0.0),
                    inset: false,
                },
            ])
            .cursor(match () {
                _ if self.picking_area() => CursorStyle::Crosshair,
                _ if on_link => CursorStyle::PointingHand,
                _ => CursorStyle::IBeam,
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.focus_handle.focus(window, cx);
                    if this.picking_area() {
                        this.begin_area(i, event.position, cx);
                        return cx.stop_propagation();
                    }
                    this.pressed_link = this.link_at(event.position).filter(|_| event.click_count == 1).map(|l| (l, event.position));
                    this.begin_selection(i, event.position, event.click_count, cx);
                    cx.stop_propagation();
                }),
            )
            .map(|page| match layers.is_empty() {
                false => page.child(paint_layers(layers, PAGE_RADIUS, cx)),
                true if failed => page.child(failed_note(dark_paper)),
                true if blank => page.child(page_skeleton(i, w, skeleton)),
                true => page,
            })
            .when(!matches.is_empty(), |page| page.child(paint_matches(matches, dark_paper)))
            .children(
                selection
                    .into_iter()
                    .map(move |r| overlay_rect(r, w, h, theme::selection())),
            )
            .children(self.area_on(i).map(|r| area_box(r, w, h)))
            .into_any_element()
    }
}

/// Whether something has been missing for longer than it usually takes. If it
/// is too early to tell, the window draws again to find out.
fn out_of_patience(since: Option<Instant>, window: &mut Window) -> bool {
    let Some(since) = since else { return false };
    let over = since.elapsed() >= PATIENCE;
    if !over {
        window.request_animation_frame();
    }
    over
}

/// Paints images of a page over each other, filling the element it is put in,
/// with the page's corners rounded by `radius`.
pub(super) fn paint_layers(
    layers: Vec<(Rc<GpuImage>, Place)>,
    radius: f32,
    cx: &mut Context<PdfViewer>,
) -> impl IntoElement + use<> {
    let view = cx.entity().downgrade();
    canvas(
        |_, _, _| (),
        move |page, _, window, cx| {
            let scale = window.scale_factor();
            let radius = theme::r(radius);
            let lost = layers.iter().any(|(image, place)| {
                let (bounds, at) = place_layer(*place, page, scale);
                let corner = |x: bool, y: bool| if x && y { radius } else { px(0.) };
                let (left, right) = (at.x0 <= 0., at.x1 >= 1.);
                let (top, bottom) = (at.y0 <= 0., at.y1 >= 1.);
                let corners = Corners {
                    top_left: corner(left, top),
                    top_right: corner(right, top),
                    bottom_right: corner(right, bottom),
                    bottom_left: corner(left, bottom),
                };
                image.paint(bounds, corners, window).is_err()
            });
            if lost {
                cx.defer(move |cx| _ = view.update(cx, |viewer, cx| viewer.images_lost(cx)));
            }
        },
    )
    .absolute()
    .size_full()
}

/// Keeps the textures of `images` for the next frame, shown in this one or not.
pub(super) fn hold_images(images: Vec<Rc<GpuImage>>, cx: &mut Context<PdfViewer>) -> impl IntoElement + use<> {
    let view = cx.entity().downgrade();
    canvas(
        |_, _, _| (),
        move |_, _, window, cx| {
            if images.iter().any(|image| image.hold(window).is_err()) {
                cx.defer(move |cx| _ = view.update(cx, |viewer, cx| viewer.images_lost(cx)));
            }
        },
    )
    .absolute()
    .size_0()
}

/// Where a layer goes in the window, and which part of the page it covers.
fn place_layer(place: Place, page: Bounds<Pixels>, scale: f32) -> (Bounds<Pixels>, Fraction) {
    let (left, top) = (f32::from(page.origin.x), f32::from(page.origin.y));
    let (w, h) = (f32::from(page.size.width), f32::from(page.size.height));
    match place {
        // One pixel of the image to one of the screen, so tiles meet without a
        // seam and text stays crisp. GPUI rounds the origin down and the size
        // up, so ask for a little less than the pixels meant.
        Place::Exact(rect) => {
            let at = |start: f32, offset: i32| ((start * scale).round() + offset as f32 + 0.25) / scale;
            let len = |pixels: i32| (pixels as f32 - 0.5) / scale;
            let bounds = Bounds::new(
                point(px(at(left, rect.x0)), px(at(top, rect.y0))),
                size(px(len(rect.width())), px(len(rect.height()))),
            );
            let end = |offset: i32, whole: f32| if offset as f32 >= (whole * scale).round() - 0.5 { 1. } else { 0.5 };
            let part = Fraction {
                x0: rect.x0 as f32,
                y0: rect.y0 as f32,
                x1: end(rect.x1, w),
                y1: end(rect.y1, h),
            };
            (bounds, part)
        }
        Place::Scaled(part) => {
            let bounds = Bounds::new(
                point(px(left + part.x0 * w), px(top + part.y0 * h)),
                size(px((part.x1 - part.x0) * w), px((part.y1 - part.y0) * h)),
            );
            (bounds, part)
        }
    }
}

/// In place of a page PDFium can't draw.
fn failed_note(dark_paper: bool) -> impl IntoElement {
    let ink = if dark_paper { gpui::white() } else { gpui::black() };
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(ink.opacity(0.6))
        .child("This page can't be shown.")
}

/// Stand-in for a page still being drawn: a heading bar and a few text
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

/// The find results on a page, in one element however many there are: a common
/// letter can be found thousands of times.
fn paint_matches(matches: Vec<(NormRect, bool)>, dark_paper: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |page, _, window, _| {
            let (w, h) = (f32::from(page.size.width), f32::from(page.size.height));
            let on_screen = window.content_mask().bounds;
            for &(rect, active) in &matches {
                let on_page = overlay_bounds(rect, w, h);
                let bounds = Bounds::new(page.origin + on_page.origin, on_page.size);
                if !bounds.intersects(&on_screen) {
                    continue;
                }
                let (fill, border) =
                    if active { (theme::match_active(dark_paper), 1.) } else { (theme::match_bg(), 0.) };
                let edge = theme::match_active_edge(dark_paper);
                window.paint_quad(quad(bounds, px(2.), fill, px(border), edge, BorderStyle::default()));
            }
        },
    )
    .absolute()
    .size_full()
}

/// The box around what is to be copied: exactly that, so it can be judged by.
fn area_box(rect: NormRect, page_w: f32, page_h: f32) -> Div {
    div()
        .absolute()
        .left(px(rect.left * page_w))
        .top(px(rect.top * page_h))
        .w(px(rect.width * page_w))
        .h(px(rect.height * page_h))
        .border_1()
        .border_color(theme::accent())
        .bg(theme::selection())
}

fn overlay_rect(rect: NormRect, page_w: f32, page_h: f32, fill: Hsla) -> Div {
    let Bounds { origin, size } = overlay_bounds(rect, page_w, page_h);
    div().absolute().left(origin.x).top(origin.y).w(size.width).h(size.height).rounded(px(2.)).bg(fill)
}

/// Where a mark over part of a page goes on it: a little larger than the part.
fn overlay_bounds(rect: NormRect, page_w: f32, page_h: f32) -> Bounds<Pixels> {
    let origin = point(px(rect.left * page_w - 1.), px(rect.top * page_h - 1.));
    let (w, h) = ((rect.width * page_w).max(2.) + 2., (rect.height * page_h).max(2.) + 2.);
    Bounds::new(origin, size(px(w), px(h)))
}
