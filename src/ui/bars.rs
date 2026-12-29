//! The controls along the bottom, in three groups: the pages, the zoom, and
//! the view (its menu, find, full screen and more). The kit draws them as
//! islands over the pages or as one bar under them.
//!
//! Each control appears once. Less frequent actions (copy, save, properties)
//! live in the More menu so the groups stay quiet. Menus open upwards.

use gpui::{prelude::*, *};

use super::input::field_around;
use crate::family::focus::{control, ring};
use crate::family::kit::{
    self, BAR_H, ISLAND_GAP, ISLAND_H, Kind, button, group, icon_button, menu, menu_heading, menu_row, menu_separator,
    mono, one_line, popover, tip,
};
use crate::pdf::PageTone;
use crate::theme::{self, fs, r, round};
use crate::viewer::keys::keys;
use crate::viewer::zoom::ZOOM_PRESETS;
use crate::viewer::{MenuKind, PdfViewer, ViewMode, ZoomMode};

/// Narrowest page area with room for the selection's note beside the islands.
const NOTE_BESIDE_W: f32 = 900.;
/// The note's text size, and the space beside it.
const NOTE_SIZE: f32 = 11.5;
const NOTE_PAD: f32 = 10.;
/// Narrowest page area with room for all the controls on one row, at the usual
/// text size. With less, the zoom keeps its menu and its keys but not its buttons.
const ALL_CONTROLS_W: f32 = 456.;
/// The view menu's choices, side by side: how wide one is, and the picture in it.
const TILE_W: f32 = 82.;
const TILE_PICTURE_H: f32 = 44.;

impl PdfViewer {
    pub(crate) fn render_controls(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let groups = vec![
            self.render_page_group(window, cx).into_any_element(),
            self.render_zoom_group(cx).into_any_element(),
            self.render_view_group(cx).into_any_element(),
        ];
        kit::dock(groups, self.frame.fullscreen).child(self.measure_controls(cx))
    }

    /// Where the window is too narrow the groups wrap, and the pages keep
    /// clear of the extra rows too. Only the layout knows when, so it says.
    fn measure_controls(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity().downgrade();
        let known = self.frame.extra_rows;
        // The bar's top border isn't in these bounds.
        let row = if self.frame.islands { ISLAND_H } else { BAR_H - 1. };
        canvas(
            move |bounds, window, _| {
                let extra = (f32::from(bounds.size.height) - row).max(0.).round();
                if (extra - known).abs() > 1. {
                    window.on_next_frame(move |_, cx| {
                        _ = view.update(cx, |viewer, cx| {
                            viewer.frame.extra_rows = extra;
                            cx.notify();
                        });
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    fn render_page_group(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let count = self.page_count();
        let (at_start, at_end) = (self.current_page == 0, self.current_page + 1 >= count);
        // As wide as the last page's number needs, so it doesn't move as pages
        // go by. The input hugs its text, to stand beside the count.
        let editing = self.page_input.read(cx).is_focused(window);
        let digit_w = f32::from(fs(12.)) * 0.6;
        let digits = count.to_string().len() as f32;
        let typed = (self.page_input.read(cx).text().chars().count() as f32).clamp(1., digits + 1.);

        group()
            .child(
                icon_button("prev-page", "prev", false, !at_start)
                    .tooltip(tip("Previous page", Some("Left")))
                    .on_click(cx.listener(|this, _, window, cx| this.change_page(-1, window, cx))),
            )
            .child(
                div()
                    .id("page-field")
                    .tooltip(tip("Go to page", Some(&keys("Ctrl G"))))
                    .child(
                        field_around(&self.page_input, window, cx)
                            // The first press takes the whole number, to type another.
                            .when(!editing, |d| {
                                d.on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| this.focus_page_input(window, cx)),
                                )
                            })
                            // Plain text among the buttons, until it is typed into.
                            .when(!editing, |d| {
                                d.bg(gpui::transparent_black()).hover(|s| s.bg(theme::hover())).cursor_pointer()
                            })
                            .justify_center()
                            .min_w(px(digit_w * (digits * 2. + 2.) + 24.))
                            .font_family(theme::mono_font())
                            .text_size(fs(12.))
                            .child(div().w(px(digit_w * typed + 4.)).h_full().child(self.page_input.clone()))
                            .child(
                                // As far from the line as the page's number is.
                                div()
                                    .flex_none()
                                    .flex()
                                    .gap(px(4.))
                                    .text_color(theme::text_faint())
                                    .child("/")
                                    .child(count.to_string()),
                            ),
                    ),
            )
            .child(
                icon_button("next-page", "next", false, !at_end)
                    .tooltip(tip("Next page", Some("Right")))
                    .on_click(cx.listener(|this, _, window, cx| this.change_page(1, window, cx))),
            )
    }

    fn render_zoom_group(&self, cx: &mut Context<Self>) -> Div {
        let open = self.open_menu == Some(MenuKind::Zoom);
        let steps = self.frame.page_area().0 >= f32::from(fs(ALL_CONTROLS_W)).max(ALL_CONTROLS_W);
        let level = button("zoom-menu", format!("{:.0}%", self.zoom * 100.0), Kind::Quiet, true)
            .min_w(fs(54.))
            .px(px(6.))
            .justify_center()
            .font_family(theme::mono_font())
            .font_weight(FontWeight::NORMAL)
            .text_size(fs(12.))
            .when(open, |d| d.bg(theme::active()).text_color(theme::text()))
            .when(!open, |d| d.tooltip(tip(format!("Zoom: {}", self.zoom_mode.label()), None)))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_menu(MenuKind::Zoom, cx)));
        let step = |id: &'static str, name: &'static str, key: &str, by: i32| {
            icon_button(id, id, false, true)
                .tooltip(tip(name, Some(&keys(key))))
                .on_click(cx.listener(move |this, _, _, cx| this.zoom_step(by, cx)))
        };
        let (less, more) = (step("zoom-out", "Zoom out", "Ctrl -", -1), step("zoom-in", "Zoom in", "Ctrl =", 1));
        group()
            .when(steps, |d| d.child(less))
            .child(
                div()
                    .relative()
                    .child(level)
                    .when(open, |d| d.child(above(self.render_zoom_menu(cx)))),
            )
            .when(steps, |d| d.child(more))
    }

    fn render_zoom_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mode = self.zoom_mode;
        let zoom = self.zoom;
        let item = |id: &'static str, text: &'static str, target: ZoomMode, key: &str, cx: &mut Context<Self>| {
            menu_row(id, text, Some(mode == target), true, Some(&keys(key))).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.set_zoom_mode(target, cx);
                    this.close_menu(cx);
                },
            ))
        };
        let presets = ZOOM_PRESETS.into_iter().enumerate().map(|(i, preset)| {
            let on = matches!(mode, ZoomMode::Custom(_)) && (zoom - preset).abs() < 0.005;
            control(div().id(("z-preset", i)), ring(0., 0.))
                .h(px(28.))
                .flex_1()
                .flex_basis(relative(0.3))
                .flex()
                .items_center()
                .justify_center()
                .rounded(r(round::ROW))
                .cursor_pointer()
                .font_family(theme::mono_font())
                .text_size(fs(11.5))
                .map(|d| match on {
                    true => d.bg(theme::active()).text_color(theme::text()),
                    false => d
                        .bg(theme::fill())
                        .text_color(theme::text_muted())
                        .hover(|s| s.bg(theme::hover()).text_color(theme::text())),
                })
                .child(format!("{:.0}%", preset * 100.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_zoom_mode(ZoomMode::Custom(preset), cx);
                    this.close_menu(cx);
                }))
        });
        let presets: Vec<_> = presets.collect();
        menu("zoom-menu-panel")
            .w(fs(216.))
            .child(item("z-fit-width", "Fit width", ZoomMode::FitWidth, "Ctrl 2", cx))
            .child(item("z-fit-page", "Fit page", ZoomMode::FitPage, "Ctrl 0", cx))
            .child(item("z-actual", "Actual size", ZoomMode::Custom(1.0), "Ctrl 1", cx))
            .child(menu_separator())
            .child(div().p(px(3.)).flex().flex_wrap().gap(px(4.)).children(presets))
    }

    fn render_view_group(&self, cx: &mut Context<Self>) -> Div {
        let full = self.frame.fullscreen;
        let finding = self.search_open;
        group()
            .child(self.render_view_menu(cx))
            .child(
                icon_button("find", "search", finding, true)
                    .tooltip(tip("Find", Some(&keys("Ctrl F"))))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.search_open {
                            this.close_find(window, cx);
                        } else {
                            this.open_find(window, cx);
                        }
                    })),
            )
            .child(
                icon_button("fullscreen", if full { "fullscreen-exit" } else { "fullscreen" }, false, true)
                    .tooltip(tip(if full { "Exit full screen" } else { "Full screen" }, Some("F")))
                    .on_click(|_, window, _| window.toggle_fullscreen()),
            )
            .child(self.render_more_menu(cx))
    }

    /// One menu for how pages are shown: layout and reading tone.
    fn render_view_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.open_menu == Some(MenuKind::View);
        let (mode, tone) = (self.view_mode, self.tone);
        div()
            .relative()
            .child(
                icon_button("view-menu", "view", open, true)
                    .when(!open, |d| d.tooltip(tip(format!("View: {} · {}", mode.label(), tone.label()), None)))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_menu(MenuKind::View, cx))),
            )
            .when(open, |d| {
                // They stay open for a look at what was chosen: a press beside
                // the menu closes it, like Esc.
                let layouts: Vec<_> = ViewMode::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(i, m)| {
                        tile(("v-mode", i), m.label(), mode == m, layout_picture(m, mode == m))
                            .on_click(cx.listener(move |this, _, window, cx| this.set_view_mode(m, window, cx)))
                    })
                    .collect();
                let tones: Vec<_> = PageTone::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(i, t)| {
                        tile(("v-tone", i), t.label(), tone == t, tone_picture(t))
                            .on_click(cx.listener(move |this, _, _, cx| this.set_tone(t, cx)))
                    })
                    .collect();
                let row = || div().flex().gap(px(4.));
                let panel = menu("view-menu-panel")
                    .child(menu_heading("Page layout"))
                    .child(row().children(layouts))
                    .child(menu_separator())
                    .child(menu_heading("Reading tone"))
                    .child(row().children(tones));
                d.child(above(panel))
            })
    }

    fn render_more_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.open_menu == Some(MenuKind::More);
        let has_selection = self.has_selection();
        div()
            .relative()
            .child(
                icon_button("more", "more", open, true)
                    .when(!open, |d| d.tooltip(tip("More", None)))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_menu(MenuKind::More, cx))),
            )
            .when(open, |d| {
                type Act = fn(&mut PdfViewer, &mut Window, &mut Context<PdfViewer>);
                let copy_keys = keys("Ctrl C");
                let action = |id: &'static str,
                              text: &'static str,
                              enabled: bool,
                              key: Option<&str>,
                              f: Act,
                              cx: &mut Context<Self>| {
                    menu_row(id, text, None, enabled, key).when(enabled, |row| {
                        row.on_click(cx.listener(move |this, _, window, cx| {
                            this.close_menu(cx);
                            f(this, window, cx);
                        }))
                    })
                };
                let panel = menu("more-menu-panel")
                    .child(action("m-copy", "Copy selection", has_selection, Some(&copy_keys), Self::copy_selection, cx))
                    .child(action("m-copy-page", "Copy page text", true, None, Self::copy_page_text, cx))
                    .child(action("m-copy-area", "Copy area as image", true, Some(&keys("Ctrl Shift C")), Self::pick_area, cx))
                    .child(menu_separator())
                    .child(action("m-print", "Print…", true, Some(&keys("Ctrl P")), Self::print, cx))
                    .child(action("m-save", "Save a copy…", true, None, Self::save_copy, cx))
                    .child(action("m-props", "Document properties", true, None, |v, _, cx| v.show_properties(cx), cx));
                d.child(above(panel))
            })
    }

    /// Where the link under the pointer leads, or "12 characters selected", in
    /// the corner of the pages. It lets the pointer through, so a selection can
    /// be dragged under it.
    pub(crate) fn render_note(&self) -> Option<Div> {
        let cover = self.frame.controls_cover();
        let area_w = self.frame.page_area().0;
        let (text, beside) = match self.hovered_link_note() {
            Some(link) => (link, cover == 0.),
            None => {
                let n = self.selected_text()?.chars().count();
                let text = format!("{n} {} selected", if n == 1 { "character" } else { "characters" });
                (text, cover == 0. || (self.frame.islands && area_w >= NOTE_BESIDE_W))
            }
        };
        Some(
            mono(NOTE_SIZE)
                .absolute()
                .left(px(ISLAND_GAP))
                .bottom(px(if beside { ISLAND_GAP } else { cover }))
                .max_w(px(area_w - ISLAND_GAP * 2.))
                .h(px(28.))
                .px(px(NOTE_PAD))
                .flex()
                .items_center()
                .rounded(r(round::ROW))
                .bg(theme::elevated())
                .border_1()
                .border_color(theme::border_strong())
                .text_color(theme::text_muted())
                .child(one_line(text)),
        )
    }
}

/// `menu` over the control that opened it (its `relative()` parent).
fn above(menu: impl IntoElement) -> impl IntoElement {
    popover(Anchor::TopRight, Anchor::BottomRight, menu)
}

/// One of a few choices that are easier to know by a picture.
fn tile(id: impl Into<ElementId>, label: &'static str, on: bool, picture: impl IntoElement) -> Stateful<Div> {
    control(div().id(id), |s| s.border_2().border_color(theme::accent()).pt(px(6.)))
        .w(fs(TILE_W))
        .pt(px(8.))
        .pb(px(6.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .rounded(r(round::ROW))
        .cursor_pointer()
        .text_size(fs(12.))
        .map(|d| match on {
            true => d.bg(theme::active()).text_color(theme::text()).font_weight(FontWeight::MEDIUM),
            false => {
                d.text_color(theme::text_muted()).hover(|s| s.bg(theme::hover()).text_color(theme::text()))
            }
        })
        .child(div().h(px(TILE_PICTURE_H)).flex().items_center().justify_center().child(picture))
        .child(label)
}

/// Pages as this layout puts them.
fn layout_picture(mode: ViewMode, on: bool) -> Div {
    let color = if on { theme::text_muted() } else { theme::text_faint().opacity(0.6) };
    let page = move |w: f32, h: f32| div().flex_none().w(px(w)).h(px(h)).rounded(r(2.5)).bg(color);
    let row = div().h_full().flex().items_center().justify_center().gap(px(3.));
    match mode {
        // The end of one, the next, and the start of the one after.
        ViewMode::Continuous => row.flex_col().overflow_hidden().children((0..3).map(|_| page(24., 26.))),
        ViewMode::SinglePage => row.child(page(29., 38.)),
        ViewMode::TwoPage => row.child(page(23., 31.)).child(page(23., 31.)),
    }
}

/// Text on a page in this tone.
fn tone_picture(tone: PageTone) -> Div {
    div()
        .w(px(54.))
        .h(px(38.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(r(round::CHIP))
        // Paper of the menu's own color still has to show.
        .border_1()
        .border_color(theme::border())
        .bg(rgb(tone.paper_rgb()))
        .text_size(px(15.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(tone.ink_rgb()))
        .child("Aa")
}
