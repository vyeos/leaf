//! The menu a right click on the pages opens.

use super::{PdfViewer, ZoomMode, keys::*};
use crate::{
    family::menu::{self, Item},
    pdf::LinkTarget,
};
use gpui::*;

impl PdfViewer {
    /// Shows what can be done where the pointer is.
    pub(crate) fn show_page_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.doc.is_none() {
            return;
        }
        let page = self.page_under(at).map_or(self.current_page, |(page, _)| page);
        let mut items = Vec::new();
        if let Some((_, link)) = self.link_at(at) {
            if let LinkTarget::Web(address) = &link {
                let address = address.clone();
                items.push(self.menu_item("Copy link", cx, move |this, _, cx| {
                    // What a mail link is for is the address alone.
                    let text = address.strip_prefix("mailto:").unwrap_or(&address).to_string();
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    this.show_osd("Copied the link", cx);
                }));
            }
            items.push(self.menu_item("Open link", cx, move |this, window, cx| this.follow_link(link.clone(), window, cx)));
            items.push(menu::separator());
        }
        items.extend([
            self.menu_item("Copy", cx, Self::copy_selection).keys(keys("Ctrl C")).enabled(self.has_selection()),
            self.menu_item("Copy page text", cx, move |this, _, cx| this.copy_text_of(page, cx)),
            menu::action("Copy area as image", CopyArea).keys(keys("Ctrl Shift C")),
            menu::separator(),
            menu::action("Back", Back).keys(keys("Alt Left")).enabled(self.can_step_history(false)),
            menu::action("Forward", Forward).keys(keys("Alt Right")).enabled(self.can_step_history(true)),
            menu::separator(),
            menu::action("Zoom in", ZoomIn).keys(keys("Ctrl =")),
            menu::action("Zoom out", ZoomOut).keys(keys("Ctrl -")),
            menu::action("Fit width", FitWidth).keys(keys("Ctrl 2")).checked(self.zoom_mode == ZoomMode::FitWidth),
            menu::action("Fit page", FitPage).keys(keys("Ctrl 0")).checked(self.zoom_mode == ZoomMode::FitPage),
            menu::action("Actual size", ActualSize).keys(keys("Ctrl 1")).checked(self.zoom_mode == ZoomMode::Custom(1.)),
            menu::separator(),
            menu::action("Print…", Print).keys(keys("Ctrl P")),
        ]);
        menu::show(at, items, window, cx);
    }

    pub(crate) fn menu_item(
        &self,
        label: &'static str,
        cx: &mut Context<Self>,
        run: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Item {
        let this = cx.entity().downgrade();
        menu::item(label, move |window, cx| _ = this.update(cx, |this, cx| run(this, window, cx)))
    }
}
