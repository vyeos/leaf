//! Leaf's own print dialog, for Linux desktops without one: the printer, the
//! pages and the copies.

use gpui::{prelude::*, *};

use super::{
    input::{InputEvent, TextInput, text_field},
    overlays::{buttons, error_line},
};
use crate::{
    family::kit::{Kind, button, card, dialog, dialog_title, hint, menu_row},
    print::linux::{Printers, typed_pages},
    theme::{self, fs},
    viewer::{Overlay, PdfViewer, keys::keys},
};

/// What was chosen.
pub struct Chosen {
    pub printer: String,
    /// From 0; `None` for all.
    pub pages: Option<Vec<usize>>,
    pub copies: usize,
}

/// The dialog's state, as long as [`Overlay::Print`] is open.
pub struct PrintDialog {
    printers: Printers,
    /// Pages in the document.
    count: usize,
    pages: Entity<TextInput>,
    copies: Entity<TextInput>,
    error: Option<String>,
    answer: flume::Sender<Chosen>,
    _subscriptions: [Subscription; 2],
}

const COPIES_MAX: usize = 999;

impl PdfViewer {
    /// Shows the dialog. `answer` gets what was chosen, or is dropped.
    pub(crate) fn ask_how_to_print(
        &mut self,
        printers: Printers,
        count: usize,
        answer: flume::Sender<Chosen>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let all = if count == 1 { "The only page".to_string() } else { format!("All {count}, or some: 1-3, 5") };
        let pages = cx.new(|cx| TextInput::new(all, window, cx));
        let copies = cx.new(|cx| TextInput::new("1", window, cx));
        let submit = |this: &mut Self, _: &Entity<TextInput>, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>| {
            if matches!(event, InputEvent::Submit { .. }) {
                this.submit_print(window, cx);
            }
        };
        let subscriptions = [cx.subscribe_in(&pages, window, submit), cx.subscribe_in(&copies, window, submit)];
        pages.focus_handle(cx).focus(window, cx);
        self.print_dialog =
            Some(PrintDialog { printers, count, pages, copies, error: None, answer, _subscriptions: subscriptions });
        self.overlay = Some(Overlay::Print);
        cx.notify();
    }

    fn submit_print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.print_dialog else { return };
        let copies = dialog.copies.read(cx).text().trim().to_string();
        let copies = if copies.is_empty() { Some(1) } else { copies.parse().ok().filter(|n| (1..=COPIES_MAX).contains(n)) };
        let pages = typed_pages(&dialog.pages.read(cx).text().to_string(), dialog.count);
        dialog.error = match (pages, copies) {
            (Ok(pages), Some(copies)) => {
                let printer = dialog.printers.names[dialog.printers.usual].clone();
                _ = dialog.answer.try_send(Chosen { printer, pages, copies });
                self.close_overlay(window, cx);
                return;
            }
            (Err(why), _) => Some(why),
            (_, None) => Some(format!("Copies can be 1 to {COPIES_MAX}.")),
        };
        cx.notify();
    }

    pub(super) fn render_print_dialog(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let state = self.print_dialog.as_ref()?;
        let label = |text: &'static str| div().flex_none().w(fs(64.)).text_color(theme::text_muted()).child(text);
        let field = |name: &'static str, input: &Entity<TextInput>| {
            div().flex().items_center().gap(px(12.)).child(label(name)).child(text_field(input, window, cx).flex_1())
        };
        let printers = state.printers.names.iter().enumerate().map(|(i, name)| {
            menu_row(("printer", i), name.clone(), Some(i == state.printers.usual), true, None).on_click(cx.listener(
                move |this, _, _, cx| {
                    if let Some(dialog) = &mut this.print_dialog {
                        dialog.printers.usual = i;
                        cx.notify();
                    }
                },
            ))
        });
        let printers: Vec<_> = printers.collect();
        let fields = [field("Pages", &state.pages), field("Copies", &state.copies)];
        Some(
            dialog("print", 420.)
                .child(dialog_title("Print"))
                .child(card().id("printers").flex_none().p(px(4.)).max_h(px(188.)).overflow_y_scroll().children(printers))
                .children(fields)
                .children(state.error.clone().map(error_line))
                .child(
                    buttons()
                        .child(
                            button("print-cancel", "Cancel", Kind::Plain, true)
                                .child(hint("Esc", Kind::Plain))
                                .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                        )
                        .child(
                            button("print-print", "Print", Kind::Primary, true)
                                .child(hint(&keys("Enter"), Kind::Primary))
                                .on_click(cx.listener(|this, _, window, cx| this.submit_print(window, cx))),
                        ),
                ),
        )
    }
}
