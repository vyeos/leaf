//! Thin scrollbars for the scroll areas (pages, thumbnails, outline). Plain
//! GPUI scrolls but draws no bar, so this draws one over the area from its
//! [`ScrollHandle`]: drag the thumb, or press the track to jump there.

use gpui::{prelude::*, *};

use crate::family::kit;
use crate::theme;
use crate::viewer::{Layout, PdfViewer};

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
    /// How much of it is in view.
    pub view_len: f32,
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
        Some(Self { track_start, track_len, thumb_len, thumb_pos, max, view_len })
    }

    /// The scroll distance that puts the thumb's start at `pointer - grab`.
    pub fn scroll_for(&self, pointer: f32, grab: f32) -> f32 {
        let room = (self.track_len - self.thumb_len).max(1.);
        ((pointer - grab - self.track_start) / room).clamp(0., 1.) * self.max
    }

    /// Where on the track something `at` into the content belongs: pressing
    /// there brings it to the middle of the view.
    pub fn place_of(&self, at: f32) -> f32 {
        let room = self.track_len - self.thumb_len;
        (self.thumb_len / 2. + (at - self.view_len / 2.) / self.max * room).clamp(0., self.track_len)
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

/// A mark on the pages' bar for a result, and the one for the active result.
const MARK: Size<f32> = Size { width: 6., height: 2. };
const MARK_ACTIVE: Size<f32> = Size { width: 8., height: 4. };

/// Where a mark `height` high goes on a track, on whole pixels and inside it.
fn mark_top(place: f32, height: f32, track_len: f32) -> f32 {
    (place - height / 2.).round().clamp(0., (track_len - height).max(0.).floor())
}

/// The marks for results at these `places` as (top, height), with those that
/// touch made one: never more than fit the track, however many results.
fn merge_marks(places: impl Iterator<Item = f32>, track_len: f32) -> Vec<(f32, f32)> {
    let mut covered = vec![false; track_len.max(0.).ceil() as usize + 1];
    for place in places {
        let top = mark_top(place, MARK.height, track_len) as usize;
        let end = (top + MARK.height as usize).min(covered.len());
        covered[top..end].fill(true);
    }
    let mut marks = Vec::new();
    let mut at = 0;
    for run in covered.chunk_by(|a, b| a == b) {
        if run[0] {
            marks.push((at as f32, run.len() as f32));
        }
        at += run.len();
    }
    marks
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
    /// Over the pages' bar while the find bar is open: where the results are.
    pub(crate) fn result_marks(&self, layout: &Layout, both: bool, cx: &App) -> Option<impl IntoElement + use<>> {
        if !self.search_open || !self.prefs.read(cx).marks {
            return None;
        }
        let geo = geometry(&self.scroll_handle, Axis::Vertical, both)?;
        let mut active = None;
        let places = self.result_heights(layout).map(|(at, is_active)| {
            let place = geo.place_of(at);
            if is_active {
                active = Some(place);
            }
            place
        });
        let marks = merge_marks(places, geo.track_len);
        if marks.is_empty() {
            return None;
        }
        let active = active.map(|place| mark_top(place, MARK_ACTIVE.height, geo.track_len));
        Some(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let mut mark = |top: f32, size: Size<f32>, color: Hsla| {
                        let at = point(bounds.right() - px(PAD + size.width), bounds.top() + px(PAD + top));
                        let bounds = Bounds::new(at, size.map(px));
                        window.paint_quad(fill(bounds, color).corner_radii(px(1.)));
                    };
                    for &(top, height) in &marks {
                        mark(top, Size { height, ..MARK }, theme::accent().opacity(0.6));
                    }
                    if let Some(top) = active {
                        mark(top, MARK_ACTIVE, theme::accent());
                    }
                },
            )
            .absolute()
            .size_full(),
        )
    }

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
    use super::{Geometry, merge_marks};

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

    #[test]
    fn a_mark_is_where_a_press_leads() {
        // Also where the thumb is longer than its share of the track.
        for max in [1200., 90_000.] {
            let geo = Geometry::new(10., 400., 400., max, 0.).unwrap();
            for at in [250., 700., max] {
                let pressed = geo.scroll_for(geo.track_start + geo.place_of(at), geo.thumb_len / 2.);
                assert!((pressed + 200. - at).abs() < 0.5, "{at} of {max}: {pressed}");
            }
            assert!(geo.place_of(0.) >= 0. && geo.place_of(max + 400.) <= 400.);
        }
    }

    #[test]
    fn marks_that_touch_are_one() {
        let marks = |places: &[f32]| merge_marks(places.iter().copied(), 100.);
        assert_eq!(marks(&[]), []);
        assert_eq!(marks(&[50., 10., 10.4]), [(9., 2.), (49., 2.)]);
        assert_eq!(marks(&[10., 12.]), [(9., 4.)]);
        // Inside the track at both ends.
        assert_eq!(marks(&[0., 100.]), [(0., 2.), (98., 2.)]);
    }
}
