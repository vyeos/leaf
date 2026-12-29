//! What shows instead of a document: the recent files with their covers, a
//! welcome where there are none, and a file that wouldn't open.

use std::path::PathBuf;

use gpui::{prelude::*, *};

use super::document_view::paint_layers;
use crate::family::focus::{control, ring};
use crate::family::kit::{self, Kind, SHOW_IN_FOLDER, button, hint, icon, one_line, path_tip};
use crate::family::menu;
use crate::family::panel::Page;
use crate::settings::Settings;
use crate::theme::{self, fs, r, round};
use crate::viewer::{
    PdfViewer,
    covers::{COVER_ROOM, RECENT_SHOWN},
    keys::keys,
    rendering::{Fraction, Place},
};

/// Recent files side by side, at most.
const ACROSS: usize = 4;
const CARD_W: f32 = COVER_ROOM + CARD_PAD * 2.;
const CARD_PAD: f32 = 14.;
const CARD_GAP: f32 = 12.;
/// Around it all.
const MARGIN: f32 = 28.;
/// A cover's corners: paper, as on the stage.
const COVER_RADIUS: f32 = 3.;

impl PdfViewer {
    pub(crate) fn render_stage_state(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("stage-state")
            // The reading area when nothing is open: it holds focus and the
            // `Reader` key context, so "?" works here too.
            .track_focus(&self.focus_handle)
            .when(self.overlay.is_none(), |d| d.key_context("Reader"))
            .relative()
            .size_full()
            .overflow_hidden()
            .map(|d| match self.open_error.clone() {
                Some((name, message)) => d.child(self.render_error(name, message, cx)),
                // A file is on its way: no welcome page flashing by.
                None if self.opening > 0 => d.when(self.opening_slow, |d| d.child(kit::loading_line())),
                None => d.child(self.render_welcome(cx)),
            })
    }

    fn render_welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let recent = cx.global::<Settings>().recent.iter();
        let recent: Vec<PathBuf> =
            recent.filter(|p| !self.missing_recent.contains(*p)).take(RECENT_SHOWN).cloned().collect();
        if !recent.is_empty() {
            return self.render_recent(recent, cx).into_any_element();
        }
        let actions = div().flex().gap(px(8.)).child(self.open_button("Open file", cx)).child(
            button("show-shortcuts", "Shortcuts", Kind::Plain, true)
                .child(hint("?", Kind::Plain))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_settings(Page::Shortcuts, cx))),
        );
        kit::empty_state(
            crate::assets::LOGO,
            "Open a PDF to read it",
            "Drop one anywhere in this window, or browse for it.",
            actions,
            None,
        )
        .into_any_element()
    }

    fn open_button(&self, label: &'static str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        button("open-file", label, Kind::Primary, true)
            .child(hint(&keys("Ctrl O"), Kind::Primary))
            .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx)))
    }

    /// The last files read, as cards: as many side by side as there is room
    /// for, in the middle of the window, or scrolling where it is too low.
    fn render_recent(&self, recent: Vec<PathBuf>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let room = self.viewport_size().0 - MARGIN * 2. + CARD_GAP;
        let across = ((room / (CARD_W + CARD_GAP)) as usize).clamp(1, ACROSS);
        let width = across as f32 * (CARD_W + CARD_GAP) - CARD_GAP;
        let cards: Vec<_> =
            recent.into_iter().enumerate().map(|(i, path)| self.recent_card(i, path, cx).into_any_element()).collect();
        let heading = div()
            .flex()
            .items_center()
            .gap(px(14.))
            .child(img(crate::assets::LOGO).flex_none().size(px(48.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(fs(20.))
                            .line_height(fs(26.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(one_line("Pick up where you left off")),
                    )
                    .child(
                        div()
                            .line_height(fs(20.))
                            .text_color(theme::text_muted())
                            .child(one_line("Or drop a PDF anywhere in this window")),
                    ),
            )
            .child(self.open_button("Open file", cx));
        div().id("recent").size_full().overflow_y_scroll().child(
            div().min_h_full().flex().flex_col().items_center().justify_center().p(px(MARGIN)).child(
                div()
                    .w(px(width))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(22.))
                    .child(heading)
                    .child(div().flex().flex_wrap().gap(px(CARD_GAP)).children(cards)),
            ),
        )
    }

    /// A recent file: its first page, its name, and where the reader is in it.
    fn recent_card(&self, i: usize, path: PathBuf, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let cover = self.covers.get(&path);
        let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let page = cx.global::<Settings>().docs.get(&path).map_or(0, |doc| doc.page) + 1;
        let place = match cover.map(|cover| cover.pages) {
            Some(1) => "1 page".into(),
            Some(pages) if page > 1 => format!("Page {} of {pages}", page.min(pages)),
            Some(pages) => format!("{pages} pages"),
            None if page > 1 => format!("Page {page}"),
            // How many there are isn't known: keep the line's place.
            None => "\u{a0}".into(),
        };
        let sheet = |w: f32, h: f32| div().relative().w(px(w)).h(px(h)).rounded(r(COVER_RADIUS));
        let picture = match cover {
            Some(cover) => {
                let layers = vec![(cover.image.clone(), Place::Scaled(Fraction::PAGE))];
                let sheet = sheet(cover.size.0, cover.size.1)
                    .bg(white())
                    .shadow(theme::small_page_shadow())
                    .child(paint_layers(layers, COVER_RADIUS, cx));
                kit::appear(("cover", i), sheet)
            }
            // On its way, or a file that shows nothing before it is opened.
            None => sheet(COVER_ROOM * 0.72, COVER_ROOM)
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::fill())
                .child(icon("page-text", 20., theme::text_faint()))
                .into_any_element(),
        };
        let full = path.display().to_string();
        let menu_path = path.clone();
        control(div().id(("recent", i)), |s| ring(0., CARD_PAD)(s).pt(px(CARD_PAD - 2.)).pb(px(9.)))
            .flex_none()
            .w(px(CARD_W))
            .px(px(CARD_PAD))
            .pt(px(CARD_PAD))
            .pb(px(11.))
            .flex()
            .flex_col()
            .rounded(r(round::CARD))
            .bg(theme::fill())
            .cursor_pointer()
            .hover(|s| s.bg(theme::hover()))
            .active(|s| s.bg(theme::active()))
            .tooltip(path_tip(full))
            .child(div().h(px(COVER_ROOM)).flex().items_center().justify_center().child(picture))
            .child(one_line(name).mt(px(12.)).line_height(fs(18.)).font_weight(FontWeight::MEDIUM))
            .child(one_line(place).text_size(fs(12.)).line_height(fs(17.)).text_color(theme::text_faint()))
            .on_click(cx.listener(move |this, _, window, cx| this.open_path(path.clone(), None, window, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    // Like any click, this one leaves the keys where they are.
                    window.prevent_default();
                    this.show_recent_menu(menu_path.clone(), event.position, window, cx);
                }),
            )
    }

    fn show_recent_menu(&self, path: PathBuf, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let (open, copy, forget) = (path.clone(), path.display().to_string(), path.clone());
        let items = vec![
            self.menu_item("Open", cx, move |this, window, cx| this.open_path(open.clone(), None, window, cx)),
            menu::separator(),
            self.menu_item(SHOW_IN_FOLDER, cx, move |_, _, cx| cx.reveal_path(&path)),
            self.menu_item("Copy path", cx, move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
            }),
            menu::separator(),
            self.menu_item("Remove from this list", cx, move |this, _, cx| this.forget_recent(&forget, cx)),
        ];
        menu::show(at, items, window, cx);
    }

    fn render_error(&self, name: String, message: String, cx: &mut Context<Self>) -> impl IntoElement {
        let actions = div().flex().gap(px(8.)).child(self.open_button("Open another file", cx)).child(
            button("dismiss-error", "Back", Kind::Plain, true).on_click(cx.listener(|this, _, _, cx| {
                this.open_error = None;
                cx.notify();
            })),
        );
        kit::error_state("Can't open this file", name.into(), message, actions)
    }
}
