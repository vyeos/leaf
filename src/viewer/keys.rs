//! Actions, their key bindings, the shortcuts Settings lists, and the
//! page-number box.
//!
//! Bindings live in three key contexts:
//!
//! - `Viewer`, on the window root: Ctrl / Cmd shortcuts and function keys.
//!   They work while typing in a text box (a box's own bindings, such as
//!   Ctrl C, sit deeper and win).
//! - `Reader`, on the focused reading area (pages, or the empty state):
//!   plain keys such as the arrows, Space and "?". The text boxes are not
//!   inside it, so typing a space in the find box types a space.
//! - `Dialog`, on the root in place of `Viewer` while a dialog is open: only
//!   Esc, so nothing else acts behind the dialog.
//!
//! Keep [`SHORTCUTS`] in step with [`bind_keys`].

use super::{Overlay, PdfViewer, ZoomMode};
use crate::family::panel::{Page, Shortcuts};
use crate::family::secondary;
use crate::ui::input::{InputEvent, TextInput};
use gpui::*;

actions!(
    viewer,
    [
        Open,
        NewTab,
        NewWindow,
        CloseTab,
        NextTab,
        PrevTab,
        Find,
        Print,
        CopySelection,
        CopyArea,
        ZoomIn,
        ZoomOut,
        ActualSize,
        FitWidth,
        FitPage,
        GoToPage,
        PrevPage,
        NextPage,
        FirstPage,
        LastPage,
        Back,
        Forward,
        ScrollUp,
        ScrollDown,
        ScreenUp,
        ScreenDown,
        ToggleSidebar,
        ToggleFullscreen,
        ToggleHelp,
        ToggleSettings,
        Escape,
    ]
);

pub fn bind_keys(cx: &mut App) {
    let viewer = Some("Viewer");
    let reader = Some("Reader");
    cx.bind_keys([
        KeyBinding::new(secondary!("o"), Open, viewer),
        KeyBinding::new(secondary!("t"), NewTab, viewer),
        KeyBinding::new(secondary!("n"), NewWindow, viewer),
        KeyBinding::new(secondary!("w"), CloseTab, viewer),
        KeyBinding::new("ctrl-tab", NextTab, viewer),
        KeyBinding::new("ctrl-shift-tab", PrevTab, viewer),
        KeyBinding::new("ctrl-pagedown", NextTab, viewer),
        KeyBinding::new("ctrl-pageup", PrevTab, viewer),
        KeyBinding::new(secondary!("f"), Find, viewer),
        KeyBinding::new(secondary!("p"), Print, viewer),
        KeyBinding::new(secondary!("c"), CopySelection, viewer),
        KeyBinding::new(secondary!("shift-c"), CopyArea, viewer),
        KeyBinding::new(secondary!("="), ZoomIn, viewer),
        KeyBinding::new(secondary!("-"), ZoomOut, viewer),
        KeyBinding::new(secondary!("0"), FitPage, viewer),
        KeyBinding::new(secondary!("1"), ActualSize, viewer),
        KeyBinding::new(secondary!("2"), FitWidth, viewer),
        KeyBinding::new(secondary!("g"), GoToPage, viewer),
        KeyBinding::new(secondary!("b"), ToggleSidebar, viewer),
        KeyBinding::new(if cfg!(target_os = "macos") { "cmd-[" } else { "alt-left" }, Back, viewer),
        KeyBinding::new(if cfg!(target_os = "macos") { "cmd-]" } else { "alt-right" }, Forward, viewer),
        KeyBinding::new("f11", ToggleFullscreen, viewer),
        KeyBinding::new(secondary!(","), ToggleSettings, Some("Viewer || Settings")),
        KeyBinding::new("escape", Escape, Some("Viewer || Settings || Dialog")),
        KeyBinding::new("left", PrevPage, reader),
        KeyBinding::new("pageup", PrevPage, reader),
        KeyBinding::new("right", NextPage, reader),
        KeyBinding::new("pagedown", NextPage, reader),
        KeyBinding::new("up", ScrollUp, reader),
        KeyBinding::new("down", ScrollDown, reader),
        KeyBinding::new("space", ScreenDown, reader),
        KeyBinding::new("shift-space", ScreenUp, reader),
        KeyBinding::new("home", FirstPage, reader),
        KeyBinding::new("end", LastPage, reader),
        // Mac keyboards have no Home / End.
        KeyBinding::new(secondary!("up"), FirstPage, reader),
        KeyBinding::new(secondary!("down"), LastPage, reader),
        KeyBinding::new("shift-/", ToggleHelp, Some("Reader || Settings")),
        KeyBinding::new("?", ToggleHelp, Some("Reader || Settings")),
        KeyBinding::new("f", ToggleFullscreen, reader),
    ]);
    // Mac tab keys: Cmd Tab is the system's app switcher.
    if cfg!(target_os = "macos") {
        cx.bind_keys([
            KeyBinding::new("cmd-shift-]", NextTab, viewer),
            KeyBinding::new("cmd-shift-[", PrevTab, viewer),
            KeyBinding::new("cmd-}", NextTab, viewer),
            KeyBinding::new("cmd-{", PrevTab, viewer),
        ]);
    }
}

/// (group, [(keys, description)]) as Settings lists them. Keys are
/// written the Windows / Linux way; [`keys`] turns them into the Mac ones.
pub const SHORTCUTS: &[(&str, &[(&str, &str)])] = &[
    (
        "Document",
        &[
            ("Ctrl O", "Open a PDF"),
            ("Ctrl P", "Print"),
            ("Ctrl F", "Find in document"),
            ("Enter / Shift Enter", "Next / previous result"),
            ("Ctrl C", "Copy selected text"),
            ("Ctrl Shift C", "Copy an area as an image"),
            ("Esc", "Close / clear selection"),
        ],
    ),
    (
        "Tabs",
        &[
            ("Ctrl Tab / Ctrl Shift Tab", "Next / previous tab"),
            ("Ctrl T", "New tab"),
            ("Ctrl W", "Close the tab"),
            ("Ctrl N", "New window"),
            ("Drag a tab", "Reorder, or move to a window"),
        ],
    ),
    (
        "Pages",
        &[
            ("Left / Right", "Previous / next page"),
            ("PgUp / PgDn", "Previous / next page"),
            ("Up / Down", "Scroll"),
            ("Space / Shift Space", "Scroll a screen down / up"),
            ("Home / End", "First / last page"),
            ("Ctrl G", "Go to page"),
            ("Alt Left / Alt Right", "Back / forward after a jump"),
        ],
    ),
    (
        "View",
        &[
            ("Ctrl = / Ctrl -", "Zoom in / out"),
            ("Ctrl wheel", "Zoom at the pointer"),
            ("Ctrl 0", "Fit page"),
            ("Ctrl 1", "Actual size"),
            ("Ctrl 2", "Fit width"),
            ("Ctrl B", "Show or hide the sidebar"),
            ("F / F11", "Full screen"),
            ("?", "Shortcuts"),
            ("Ctrl ,", "Settings"),
            ("Tab", "Go through the controls"),
        ],
    ),
];

/// Shortcut text as it reads on this system: as written on Windows and
/// Linux; on macOS Ctrl becomes Cmd, and keys a Mac keyboard lacks become
/// the Mac ones that [`bind_keys`] also accepts.
pub fn keys(label: &str) -> String {
    if !cfg!(target_os = "macos") {
        return label.to_string();
    }
    label
        // Cmd Tab is the system's app switcher.
        .replace("Ctrl Tab / Ctrl Shift Tab", "Cmd Shift ] / Cmd Shift [")
        .replace("Ctrl wheel", "Cmd scroll")
        .replace("Alt Left", "Cmd [")
        .replace("Alt Right", "Cmd ]")
        .replace("Home / End", "Cmd Up / Cmd Down")
        .replace("Ctrl ", "Cmd ")
        .replace("Enter", "Return")
}

/// [`SHORTCUTS`] for the Settings window.
pub fn shortcuts() -> Shortcuts {
    let rows = |rows: &[(&'static str, &'static str)]| {
        rows.iter().map(|&(combo, what)| (keys(combo).into(), what.into())).collect()
    };
    SHORTCUTS.iter().map(|&(group, list)| (group.into(), rows(list))).collect()
}

const ARROW_SCROLL: f32 = 64.0;

impl PdfViewer {
    /// True while a dialog (not Settings) is open.
    pub(crate) fn dialog_open(&self) -> bool {
        self.overlay.as_ref().is_some_and(|o| *o != Overlay::Settings)
    }

    /// The root's key context: `Viewer`, but `Dialog` or `Settings` while one is
    /// open, so that no key acts on the document behind it. Letters typed into
    /// the search in Settings aren't shortcuts either.
    pub(crate) fn root_key_context(&self, cx: &App) -> &'static str {
        match self.overlay {
            None => "Viewer",
            Some(Overlay::Settings) if self.family.read(cx).typing() => "Searching",
            Some(Overlay::Settings) => "Settings",
            Some(_) => "Dialog",
        }
    }

    /// Hooks every action up to the element carrying the root key context.
    pub(crate) fn on_actions(&self, root: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        root.on_action(cx.listener(|this, _: &Open, window, cx| this.open_dialog(window, cx)))
            .on_action(cx.listener(|this, _: &NewTab, window, cx| this.new_tab(window, cx)))
            .on_action(cx.listener(|_, _: &NewWindow, _, cx| {
                crate::open_window(None, None, cx).detach();
            }))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| this.close_active_tab(window, cx)))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| this.cycle_tab(1, window, cx)))
            .on_action(cx.listener(|this, _: &PrevTab, window, cx| this.cycle_tab(-1, window, cx)))
            .on_action(cx.listener(|this, _: &Find, window, cx| {
                if this.has_document() {
                    this.open_find(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Print, window, cx| this.print(window, cx)))
            .on_action(cx.listener(|this, _: &CopySelection, window, cx| {
                if this.has_selection() {
                    this.copy_selection(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CopyArea, window, cx| this.pick_area(window, cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom_step(1, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom_step(-1, cx)))
            .on_action(cx.listener(|this, _: &ActualSize, _, cx| this.set_zoom_mode(ZoomMode::Custom(1.0), cx)))
            .on_action(cx.listener(|this, _: &FitWidth, _, cx| this.set_zoom_mode(ZoomMode::FitWidth, cx)))
            .on_action(cx.listener(|this, _: &FitPage, _, cx| this.set_zoom_mode(ZoomMode::FitPage, cx)))
            .on_action(cx.listener(|this, _: &GoToPage, window, cx| {
                if this.has_document() {
                    this.focus_page_input(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PrevPage, window, cx| this.change_page(-1, window, cx)))
            .on_action(cx.listener(|this, _: &NextPage, window, cx| this.change_page(1, window, cx)))
            .on_action(cx.listener(|this, _: &FirstPage, window, cx| this.go_to_page(0, window, cx)))
            .on_action(cx.listener(|this, _: &LastPage, window, cx| {
                this.go_to_page(this.page_count().saturating_sub(1), window, cx)
            }))
            .on_action(cx.listener(|this, _: &Back, window, cx| this.step_history(false, window, cx)))
            .on_action(cx.listener(|this, _: &Forward, window, cx| this.step_history(true, window, cx)))
            // The buttons at the side of some mice.
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| this.step_history(false, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, window, cx| this.step_history(true, window, cx)),
            )
            .on_action(cx.listener(|this, _: &ScrollUp, window, cx| this.scroll_by(-ARROW_SCROLL, window, cx)))
            .on_action(cx.listener(|this, _: &ScrollDown, window, cx| this.scroll_by(ARROW_SCROLL, window, cx)))
            .on_action(cx.listener(|this, _: &ScreenUp, window, cx| {
                this.scroll_by(-this.screenful(), window, cx)
            }))
            .on_action(cx.listener(|this, _: &ScreenDown, window, cx| {
                this.scroll_by(this.screenful(), window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(cx.listener(|_, _: &ToggleFullscreen, window, _| window.toggle_fullscreen()))
            .on_action(cx.listener(|this, _: &ToggleHelp, _, cx| this.toggle_settings(Page::Shortcuts, cx)))
            .on_action(cx.listener(|this, _: &ToggleSettings, _, cx| this.toggle_settings(Page::Look, cx)))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.escape(window, cx)))
    }

    /// Esc closes or clears the topmost thing: a menu, then a dialog or
    /// Settings, then choosing an area, an edit in the page box, the find bar, the
    /// text selection, and last full screen.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_menu.is_some() {
            self.close_menu(cx);
        } else if self.overlay.is_some() {
            self.close_overlay(window, cx);
        } else if self.picking_area() {
            self.stop_picking(cx);
        } else if self.page_input.read(cx).is_focused(window) {
            self.reset_page_input(window, cx);
            self.focus_handle.focus(window, cx);
        } else if self.search_open {
            self.close_find(window, cx);
        } else if self.has_selection() {
            self.clear_selection(cx);
        } else if window.is_fullscreen() {
            window.toggle_fullscreen();
        }
    }

    /// Shows the current page in the page box, unless the user is typing in it.
    pub(crate) fn sync_page_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page_input.read(cx).is_focused(window) {
            return;
        }
        self.reset_page_input(window, cx);
    }

    pub(crate) fn reset_page_input(&self, _window: &mut Window, cx: &mut Context<Self>) {
        let text = if self.has_document() { (self.current_page + 1).to_string() } else { String::new() };
        self.page_input.update(cx, |input, cx| input.set_text(text, cx));
    }

    /// Go to page: focus the page box with its number selected.
    pub(crate) fn focus_page_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.page_input.focus_handle(cx);
        handle.focus(window, cx);
        self.page_input.update(cx, |input, cx| input.select_all_text(cx));
    }

    pub(crate) fn on_page_input_event(
        &mut self,
        input: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Focus => input.update(cx, |input, cx| input.select_all_text(cx)),
            InputEvent::Submit { .. } => {
                let raw = input.read(cx).text().trim().to_string();
                let count = self.page_count();
                match raw.parse::<usize>() {
                    Ok(n) if count > 0 => {
                        self.focus_handle.focus(window, cx);
                        self.go_to_page(n.clamp(1, count) - 1, window, cx);
                        // Show the clamped value even if the page didn't change.
                        self.reset_page_input(window, cx);
                    }
                    _ => {
                        self.reset_page_input(window, cx);
                        input.update(cx, |input, cx| input.select_all_text(cx));
                    }
                }
            }
            InputEvent::Blur => self.reset_page_input(window, cx),
            InputEvent::Changed => {}
        }
    }
}
