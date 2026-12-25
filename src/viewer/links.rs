//! Links on the pages: which one the pointer is on, and following it.

use super::PdfViewer;
use crate::pdf::{LinkTarget, engine};
use gpui::*;

/// A press that moved less than this is a click, not the start of a selection.
const CLICK_WITHIN: f32 = 4.;

impl PdfViewer {
    /// The page at a window position, and where on it, in parts of the page.
    pub(crate) fn page_under(&self, position: Point<Pixels>) -> Option<(usize, (f32, f32))> {
        let bounds = self.scroll_handle.bounds();
        if !bounds.contains(&position) {
            return None;
        }
        let (sx, sy) = self.scroll_position();
        let x = f32::from(position.x - bounds.origin.x) + sx;
        let y = f32::from(position.y - bounds.origin.y) + sy;
        let layout = self.layout();
        let slot = layout.visible(y, y, 0).iter().find(|s| x >= s.x && x <= s.x + s.w && y >= s.y && y <= s.y + s.h)?;
        Some((slot.index, ((x - slot.x) / slot.w, (y - slot.y) / slot.h)))
    }

    /// The link at a window position, and its page.
    pub(crate) fn link_at(&self, position: Point<Pixels>) -> Option<(usize, LinkTarget)> {
        let (page, (x, y)) = self.page_under(position)?;
        let link = self.cache.links.get(&page)?.iter().find(|l| l.rect.contains(x, y))?;
        Some((page, link.target.clone()))
    }

    /// Finds the link under the pointer, after either has moved; whether that
    /// changed. Not while a drag is under way, or where something is over the
    /// pages.
    pub(crate) fn find_hovered_link(&mut self, pointer: Point<Pixels>) -> bool {
        let dragging = self.picking_area() || self.has_selection() && self.is_selecting || self.scroll_drag.is_some() || self.resizing_sidebar;
        let over = self.pointer_on_pages && !dragging && self.overlay.is_none() && self.open_menu.is_none();
        let link = if over { self.link_at(pointer) } else { None };
        let changed = link != self.hovered_link;
        self.hovered_link = link;
        changed
    }

    /// What the note in the corner says of the link under the pointer.
    pub(crate) fn hovered_link_note(&self) -> Option<String> {
        let (_, target) = self.hovered_link.as_ref()?;
        Some(match target {
            LinkTarget::Page { index, .. } => format!("Page {}", index + 1),
            LinkTarget::Web(address) => address.clone(),
        })
    }

    /// The button was let go: follows the link it was pressed on, if that is
    /// all it did.
    pub(crate) fn release_link(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((pressed, at)) = self.pressed_link.take() else { return };
        let moved = position - at;
        if f32::from(moved.x).hypot(moved.y.into()) < CLICK_WITHIN && self.link_at(position).is_some_and(|l| l == pressed) {
            self.clear_selection(cx);
            self.follow_link(pressed.1, window, cx);
        }
    }

    pub(crate) fn follow_link(&mut self, target: LinkTarget, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            LinkTarget::Web(address) => cx.open_url(&address),
            LinkTarget::Page { index, at: None } => self.go_to_page(index, window, cx),
            LinkTarget::Page { index, at: Some(at) } => {
                let Some(doc) = &self.doc else { return };
                let id = doc.handle.id();
                // Only the page itself knows how it is turned and cropped.
                let down = engine().ask(&doc.handle, move |doc| doc.down_page(index, at));
                cx.spawn_in(window, async move |this, cx| {
                    let down = down.get().await.flatten().unwrap_or(0.);
                    _ = this.update_in(cx, |this, window, cx| {
                        if this.doc.as_ref().is_some_and(|d| d.handle.id() == id) {
                            this.go_to_point(index, down, window, cx);
                        }
                    });
                })
                .detach();
            }
        }
    }
}
