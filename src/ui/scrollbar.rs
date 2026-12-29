//! Thin scrollbars for the scroll areas (pages, thumbnails, outline). Plain
//! GPUI scrolls but draws no bar, so this draws one over the area from its
//! [`ScrollHandle`]: drag the thumb, or press the track to jump there.

use gpui::{prelude::*, *};

use crate::family::kit;
use crate::theme;
use crate::viewer::PdfViewer;

/// Which scroll area a bar belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollTarget {
    Pages,
    Thumbs,
    Outline,
}

/// A thumb being dragged: `grab` is where the pointer holds it, from its start.
#[derive(Clone, Copy, Debug)]
pub struct ScrollDrag {
    pub target: ScrollTarget,
    pub axis: Axis,
    pub grab: f32,
}

/// Width of the bar's hit area. The thumb itself is narrower, and wider with the
/// pointer on the bar.
const BAR: f32 = 12.;
const THUMB: f32 = 4.;
const THUMB_HELD: f32 = 7.;
const MIN_THUMB: f32 = 24.;
const PAD: f32 = 2.;

/// Where the track and thumb sit along one axis, in window pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub track_start: f32,
    pub track_len: f32,
    pub thumb_len: f32,
    pub thumb_pos: f32,
    /// How far the area scrolls along this axis.
    pub max: f32,
}

impl Geometry {
    /// For a view `view_len` long showing `max` more, scrolled `scrolled` in,
    /// with the track starting at `track_start` and `track_len` long.
    pub fn new(track_start: f32, track_len: f32, view_len: f32, max: f32, scrolled: f32) -> Option<Self> {
        if max < 1. || track_len < MIN_THUMB * 2. {
            return None;
        }
        let thumb_len = (track_len * view_len / (view_len + max)).clamp(MIN_THUMB, track_len);
        let thumb_pos = (scrolled / max).clamp(0., 1.) * (track_len - thumb_len);
        Some(Self { track_start, track_len, thumb_len, thumb_pos, max })
    }

    /// The scroll distance that puts the thumb's start at `pointer - grab`.
    pub fn scroll_for(&self, pointer: f32, grab: f32) -> f32 {
        let room = (self.track_len - self.thumb_len).max(1.);
        ((pointer - grab - self.track_start) / room).clamp(0., 1.) * self.max
    }
}

/// The bar's geometry for `handle` along `axis`, or `None` when nothing scrolls.
/// `both` leaves room at the end for the other axis's bar.
pub fn geometry(handle: &ScrollHandle, axis: Axis, both: bool) -> Option<Geometry> {
    let bounds = handle.bounds();
    let max = handle.max_offset();
    let offset = handle.offset();
    let end_room = if both { BAR } else { 0. };
    match axis {
        Axis::Vertical => Geometry::new(
            f32::from(bounds.origin.y) + PAD,
            f32::from(bounds.size.height) - PAD * 2. - end_room,
            f32::from(bounds.size.height),
            f32::from(max.y),
            -f32::from(offset.y),
        ),
        Axis::Horizontal => Geometry::new(
            f32::from(bounds.origin.x) + PAD,
            f32::from(bounds.size.width) - PAD * 2. - end_room,
            f32::from(bounds.size.width),
            f32::from(max.x),
            -f32::from(offset.x),
        ),
    }
}

/// A bar over the right (vertical) or bottom (horizontal) edge of its
/// parent, which must be the scroll area's positioned wrapper.
pub fn scrollbar(
    handle: &ScrollHandle,
    target: ScrollTarget,
    axis: Axis,
    both: bool,
    dragging: bool,
    cx: &mut Context<PdfViewer>,
) -> Option<Stateful<Div>> {
    let geo = geometry(handle, axis, both)?;
    let vertical = axis == Axis::Vertical;
    let id = ElementId::from((if vertical { "vbar" } else { "hbar" }, target as usize));
    let group = SharedString::from(format!("{id}"));
    let thumb_at = PAD + geo.thumb_pos;
    let thumb_color = if dragging { theme::text_faint() } else { theme::track() };

    Some(
        div()
            .id(id)
            .group(group.clone())
            .absolute()
            .occlude()
            .map(|d| if vertical { d.top_0().bottom_0().right_0().w(px(BAR)) } else { d.left_0().right_0().bottom_0().h(px(BAR)) })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let pointer = f32::from(if vertical { event.position.y } else { event.position.x });
                    let on_thumb = pointer >= geo.track_start + geo.thumb_pos
                        && pointer <= geo.track_start + geo.thumb_pos + geo.thumb_len;
                    // On the thumb: hold it where it was grabbed. On the track: centre it there.
                    let grab = if on_thumb { pointer - geo.track_start - geo.thumb_pos } else { geo.thumb_len / 2. };
                    this.scroll_drag = Some(ScrollDrag { target, axis, grab });
                    this.drag_scrollbar(pointer, cx);
                    cx.stop_propagation();
                }),
            )
            .child(
                div()
                    .absolute()
                    .rounded(theme::pill())
                    .bg(thumb_color)
                    .map(|d| {
                        let (side, width) = (px(PAD), px(if dragging { THUMB_HELD } else { THUMB }));
                        let held = move |s: StyleRefinement| {
                            let s = s.bg(theme::text_faint());
                            if vertical { s.w(px(THUMB_HELD)) } else { s.h(px(THUMB_HELD)) }
                        };
                        let d = if vertical {
                            d.top(px(thumb_at)).h(px(geo.thumb_len)).right(side).w(width)
                        } else {
                            d.left(px(thumb_at)).w(px(geo.thumb_len)).bottom(side).h(width)
                        };
                        d.group_hover(group, held)
                    }),
            ),
    )
}

/// Beside the pages' thumb while it is dragged: which page that is, as they go
/// by too fast to tell.
pub fn page_beside(handle: &ScrollHandle, both: bool, page: usize, count: usize) -> Option<Div> {
    const H: f32 = 28.;
    let geo = geometry(handle, Axis::Vertical, both)?;
    let middle = PAD + geo.thumb_pos + geo.thumb_len / 2.;
    let top = (middle - H / 2.).clamp(PAD, (geo.track_len - H).max(PAD));
    Some(
        kit::mono(12.)
            .absolute()
            .top(px(top))
            .right(px(BAR + 8.))
            .h(px(H))
            .px(px(11.))
            .flex()
            .items_center()
            .gap(px(5.))
            .rounded(theme::r(theme::round::ROW))
            .bg(theme::elevated())
            .border_1()
            .border_color(theme::border_strong())
            .child((page + 1).to_string())
            .child(div().text_color(theme::text_faint()).child(format!("/ {count}"))),
    )
}

impl PdfViewer {
    fn scroll_handle_for(&self, target: ScrollTarget) -> &ScrollHandle {
        match target {
            ScrollTarget::Pages => &self.scroll_handle,
            ScrollTarget::Thumbs => &self.thumb_scroll_handle,
            ScrollTarget::Outline => &self.outline_scroll_handle,
        }
    }

    /// Moves the dragged thumb to follow the pointer (a window coordinate along its axis).
    pub(crate) fn drag_scrollbar(&mut self, pointer: f32, cx: &mut Context<Self>) {
        let Some(drag) = self.scroll_drag else { return };
        let handle = self.scroll_handle_for(drag.target);
        let max = handle.max_offset();
        let both = f32::from(max.x) >= 1. && f32::from(max.y) >= 1.;
        let Some(geo) = geometry(handle, drag.axis, both) else { return };
        let to = geo.scroll_for(pointer, drag.grab);
        match drag.target {
            ScrollTarget::Pages => {
                let (x, y) = self.scroll_position();
                match drag.axis {
                    Axis::Vertical => self.set_scroll_position(x, to),
                    Axis::Horizontal => self.set_scroll_position(to, y),
                }
            }
            _ => {
                let offset = handle.offset();
                handle.set_offset(match drag.axis {
                    Axis::Vertical => point(offset.x, px(-to)),
                    Axis::Horizontal => point(px(-to), offset.y),
                });
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::Geometry;

    #[test]
    fn thumb_tracks_the_scroll_position() {
        // A 400 px view of 1600 px of content, on a 400 px track.
        let geo = Geometry::new(0., 400., 400., 1200., 600.).unwrap();
        assert_eq!(geo.thumb_len, 100.);
        assert_eq!(geo.thumb_pos, 150.);
        // Dragging the thumb's start back to where it is keeps the position.
        assert_eq!(geo.scroll_for(150. + 10., 10.), 600.);
        // Past either end clamps.
        assert_eq!(geo.scroll_for(-50., 0.), 0.);
        assert_eq!(geo.scroll_for(900., 0.), 1200.);
        // Nothing to scroll: no bar.
        assert!(Geometry::new(0., 400., 400., 0., 0.).is_none());
    }
}
