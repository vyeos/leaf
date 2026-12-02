mod pdf_doc;

use gpui_kit::{
    component::input::{Input, InputEvent, InputState},
    prelude::FluentBuilder,
    *,
};
use pdf_doc::{
    NormRect, PageChar, PageSize, SearchMatch, collect_page_sizes, extract_page_chars,
    get_pdfium, render_page_png, search_document,
};
use pdfium_render::prelude::PdfDocument;

use std::{
    collections::HashMap,
    path::PathBuf,
};

const BACKGROUND: u32 = 0x111111;
const PANEL: u32 = 0x191919;
const SURFACE: u32 = 0x222222;
const SURFACE_HOVER: u32 = 0x2D2D2D;
const BORDER: u32 = 0x333333;
const TEXT: u32 = 0xEEEEEE;
const MUTED: u32 = 0x888888;
const ACCENT: u32 = 0xE5A34B;

const BASE_SCALE: f32 = 1.35;
const PAGE_GAP: f32 = 20.0;
const VIEWER_PADDING: f32 = 20.0;
const THUMB_WIDTH: f32 = 164.0;
const THUMB_GAP: f32 = 10.0;

#[derive(Clone, Copy, Debug)]
struct TextSelection {
    page_index: usize,
    anchor_char: usize,
    focus_char: usize,
}

impl TextSelection {
    fn range(&self) -> (usize, usize) {
        if self.anchor_char <= self.focus_char {
            (self.anchor_char, self.focus_char)
        } else {
            (self.focus_char, self.anchor_char)
        }
    }
}

struct PdfViewer {
    focus_handle: FocusHandle,
    scroll_handle: ScrollHandle,
    thumb_scroll_handle: ScrollHandle,

    pdf_path: Option<PathBuf>,
    document: Option<PdfDocument<'static>>,
    doc_id: u64,
    page_sizes: Vec<PageSize>,
    current_page: usize,
    zoom: f32,
    status: String,

    // Lazy render caches
    page_cache: HashMap<(usize, u32), PathBuf>,
    thumb_cache: HashMap<usize, PathBuf>,
    page_chars_cache: HashMap<usize, Vec<PageChar>>,

    // Page jump input
    page_input: Entity<InputState>,

    // Search (Ctrl + F)
    search_open: bool,
    search_input: Entity<InputState>,
    search_query: String,
    search_matches: Vec<SearchMatch>,
    active_match: Option<usize>,

    // Text selection
    selection: Option<TextSelection>,
    is_selecting: bool,

    _subscriptions: Vec<Subscription>,
}

impl PdfViewer {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let page_input = cx.new(|cx| InputState::new(window, cx).default_value("0"));
        let search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search in PDF...")
                .default_value("")
        });

        let page_sub = cx.subscribe_in(&page_input, window, Self::on_page_input_event);
        let search_sub = cx.subscribe_in(&search_input, window, Self::on_search_input_event);

        Self {
            focus_handle,
            scroll_handle: ScrollHandle::new(),
            thumb_scroll_handle: ScrollHandle::new(),
            pdf_path: None,
            document: None,
            doc_id: 0,
            page_sizes: Vec::new(),
            current_page: 0,
            zoom: 1.0,
            status: "Open a PDF (Ctrl+O) to start reading".into(),
            page_cache: HashMap::new(),
            thumb_cache: HashMap::new(),
            page_chars_cache: HashMap::new(),
            page_input,
            search_open: false,
            search_input,
            search_query: String::new(),
            search_matches: Vec::new(),
            active_match: None,
            selection: None,
            is_selecting: false,
            _subscriptions: vec![page_sub, search_sub],
        }
    }

    fn zoom_bucket(&self) -> u32 {
        (self.zoom * 100.0).round() as u32
    }

    fn page_display_size(&self, page_index: usize) -> (f32, f32) {
        let size = self.page_sizes[page_index];
        (
            size.width_pts * BASE_SCALE * self.zoom,
            size.height_pts * BASE_SCALE * self.zoom,
        )
    }

    fn page_y_offset(&self, page_index: usize) -> f32 {
        let mut y = VIEWER_PADDING;
        for i in 0..page_index.min(self.page_sizes.len()) {
            let (_, h) = self.page_display_size(i);
            y += h + PAGE_GAP;
        }
        y
    }

    fn sync_current_page_from_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page_sizes.is_empty() {
            return;
        }

        let scroll_y: f32 = (-self.scroll_handle.offset().y).max(px(0.0)).into();
        let viewport_h: f32 = self.scroll_handle.bounds().size.height.into();
        let probe_y = scroll_y + (viewport_h * 0.25).max(40.0);

        let mut y = VIEWER_PADDING;
        let mut found = 0;
        for i in 0..self.page_sizes.len() {
            let (_, h) = self.page_display_size(i);
            if probe_y >= y && probe_y <= y + h + PAGE_GAP {
                found = i;
                break;
            }
            if probe_y > y + h + PAGE_GAP {
                found = i;
            }
            y += h + PAGE_GAP;
        }

        if found != self.current_page {
            self.current_page = found;
            self.sync_page_input(window, cx);
        }
    }

    fn sync_page_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page_input.focus_handle(cx).is_focused(window) {
            return;
        }
        let text = if self.page_sizes.is_empty() {
            "0".to_string()
        } else {
            format!("{}", self.current_page + 1)
        };
        self.page_input
            .update(cx, |state, cx| state.set_value(text, window, cx));
    }

    fn open_pdf(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let pdfium = match get_pdfium() {
            Ok(p) => p,
            Err(err) => {
                self.status = err.to_string();
                return;
            }
        };

        let doc = match pdfium.load_pdf_from_file(&path, None) {
            Ok(d) => d,
            Err(err) => {
                self.status = format!("Failed to open PDF: {err}");
                return;
            }
        };

        let sizes = collect_page_sizes(&doc);
        if sizes.is_empty() {
            self.status = "This PDF contains no pages".into();
            return;
        }

        self.doc_id += 1;
        self.pdf_path = Some(path.clone());
        self.document = Some(doc);
        self.page_sizes = sizes;
        self.current_page = 0;
        self.zoom = 1.0;
        self.page_cache.clear();
        self.thumb_cache.clear();
        self.page_chars_cache.clear();
        self.search_matches.clear();
        self.active_match = None;
        self.selection = None;
        self.is_selecting = false;

        self.scroll_handle.set_offset(point(px(0.0), px(0.0)));
        self.thumb_scroll_handle.set_offset(point(px(0.0), px(0.0)));
        self.sync_page_input(window, cx);

        if !self.search_query.is_empty() {
            self.run_search();
        }

        self.status = format!(
            "Opened {} ({} pages)",
            path.file_name().unwrap_or_default().to_string_lossy(),
            self.page_sizes.len()
        );
    }

    fn open_pdf_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("PDF Documents", &["pdf"])
            .pick_file()
        {
            self.open_pdf(path, window, cx);
            cx.notify();
        }
    }

    fn jump_to_page(&mut self, page_index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.page_sizes.is_empty() {
            return;
        }
        let target = page_index.min(self.page_sizes.len() - 1);
        self.current_page = target;
        let y = (self.page_y_offset(target) - VIEWER_PADDING * 0.5).max(0.0);
        self.scroll_handle.set_offset(point(px(0.0), px(-y)));
        self.sync_page_input(window, cx);

        // Keep thumbnail sidebar roughly aligned with active page
        let thumb_y: f32 = target as f32 * (THUMB_WIDTH * 1.3 + THUMB_GAP + 24.0);
        let current_thumb_scroll: f32 = (-self.thumb_scroll_handle.offset().y).max(px(0.0)).into();
        let thumb_vp_h: f32 = self.thumb_scroll_handle.bounds().size.height.into();
        if thumb_vp_h > 0.0 && (thumb_y < current_thumb_scroll || thumb_y > current_thumb_scroll + thumb_vp_h - 120.0) {
            self.thumb_scroll_handle
                .set_offset(point(px(0.0), px(-(thumb_y - 40.0).max(0.0))));
        }

        cx.notify();
    }

    fn change_page(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.page_sizes.is_empty() {
            return;
        }
        let next = (self.current_page as isize + delta)
            .clamp(0, self.page_sizes.len() as isize - 1) as usize;
        self.jump_to_page(next, window, cx);
    }

    fn set_zoom(&mut self, next_zoom: f32, cx: &mut Context<Self>) {
        if self.page_sizes.is_empty() {
            return;
        }
        let old_zoom = self.zoom;
        let clamped = next_zoom.clamp(0.5, 3.0);
        if (clamped - old_zoom).abs() < 0.001 {
            return;
        }

        let old_scroll_y: f32 = (-self.scroll_handle.offset().y).max(px(0.0)).into();
        let ratio = clamped / old_zoom;
        self.zoom = clamped;
        self.scroll_handle
            .set_offset(point(px(0.0), px(-(old_scroll_y * ratio))));
        cx.notify();
    }

    fn change_zoom(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.set_zoom(self.zoom + delta, cx);
    }

    fn visible_page_range(&self) -> (usize, usize) {
        if self.page_sizes.is_empty() {
            return (0, 0);
        }
        let scroll_y: f32 = (-self.scroll_handle.offset().y).max(px(0.0)).into();
        let viewport_h: f32 = {
            let h: f32 = self.scroll_handle.bounds().size.height.into();
            if h > 10.0 { h } else { 900.0 }
        };

        let mut y = VIEWER_PADDING;
        let mut first = self.page_sizes.len() - 1;
        let mut last = 0;
        let mut found_any = false;

        for i in 0..self.page_sizes.len() {
            let (_, h) = self.page_display_size(i);
            let bottom = y + h;
            if bottom >= scroll_y && y <= scroll_y + viewport_h {
                if !found_any {
                    first = i;
                    found_any = true;
                }
                last = i;
            }
            y = bottom + PAGE_GAP;
        }

        if !found_any {
            let p = self.current_page.min(self.page_sizes.len() - 1);
            (p.saturating_sub(1), (p + 1).min(self.page_sizes.len() - 1))
        } else {
            (
                first.saturating_sub(1),
                (last + 1).min(self.page_sizes.len() - 1),
            )
        }
    }

    fn ensure_lazy_pages_rendered(&mut self) {
        let Some(doc) = self.document.as_ref() else {
            return;
        };
        if self.page_sizes.is_empty() {
            return;
        }

        let bucket = self.zoom_bucket();
        let (first, last) = self.visible_page_range();
        let mut rendered_this_frame = 0;

        for i in first..=last {
            if !self.page_cache.contains_key(&(i, bucket)) {
                let (w_px, _) = self.page_display_size(i);
                let target_w = w_px.round().max(100.0) as i32;
                match render_page_png(doc, self.doc_id, i, target_w, "page") {
                    Ok(path) => {
                        self.page_cache.insert((i, bucket), path);
                    }
                    Err(err) => {
                        self.status = format!("Render error on page {}: {err}", i + 1);
                    }
                }
                rendered_this_frame += 1;
                if rendered_this_frame >= 4 {
                    break;
                }
            }
        }

        // Lazy thumbnails around visible sidebar scroll / current page
        let thumb_scroll_y: f32 = (-self.thumb_scroll_handle.offset().y).max(px(0.0)).into();
        let thumb_vp_h: f32 = {
            let h: f32 = self.thumb_scroll_handle.bounds().size.height.into();
            if h > 10.0 { h } else { 700.0 }
        };
        let approx_item_h = THUMB_WIDTH * 1.35 + THUMB_GAP + 24.0;
        let thumb_first = ((thumb_scroll_y / approx_item_h).floor() as usize)
            .saturating_sub(2)
            .min(self.page_sizes.len() - 1);
        let thumb_last = (((thumb_scroll_y + thumb_vp_h) / approx_item_h).ceil() as usize + 2)
            .min(self.page_sizes.len() - 1);

        let mut thumbs_rendered = 0;
        for i in thumb_first..=thumb_last {
            if !self.thumb_cache.contains_key(&i) {
                if let Ok(path) =
                    render_page_png(doc, self.doc_id, i, THUMB_WIDTH as i32, "thumb")
                {
                    self.thumb_cache.insert(i, path);
                }
                thumbs_rendered += 1;
                if thumbs_rendered >= 6 {
                    break;
                }
            }
        }
    }

    fn ensure_page_chars(&mut self, page_index: usize) -> Option<&Vec<PageChar>> {
        if !self.page_chars_cache.contains_key(&page_index) {
            let doc = self.document.as_ref()?;
            if let Ok(chars) = extract_page_chars(doc, page_index) {
                self.page_chars_cache.insert(page_index, chars);
            }
        }
        self.page_chars_cache.get(&page_index)
    }

    fn point_to_norm_on_page(
        &self,
        page_index: usize,
        window_pos: Point<Pixels>,
    ) -> Option<(f32, f32)> {
        let scroll_bounds = self.scroll_handle.bounds();
        let scroll_offset = self.scroll_handle.offset();
        let (w_px, h_px) = self.page_display_size(page_index);
        let scroll_w: f32 = scroll_bounds.size.width.into();
        let origin_x: f32 = scroll_bounds.origin.x.into();
        let origin_y: f32 = scroll_bounds.origin.y.into();
        let off_x: f32 = scroll_offset.x.into();
        let off_y: f32 = scroll_offset.y.into();
        let pos_x: f32 = window_pos.x.into();
        let pos_y: f32 = window_pos.y.into();

        let page_left = origin_x + ((scroll_w - w_px) * 0.5).max(0.0) + off_x;
        let page_top = origin_y + self.page_y_offset(page_index) + off_y;

        let nx = ((pos_x - page_left) / w_px.max(1.0)).clamp(0.0, 1.0);
        let ny = ((pos_y - page_top) / h_px.max(1.0)).clamp(0.0, 1.0);
        Some((nx, ny))
    }

    fn nearest_char_index(chars: &[PageChar], nx: f32, ny: f32) -> Option<usize> {
        let mut best_idx = None;
        let mut best_dist = f32::MAX;
        for (i, ch) in chars.iter().enumerate() {
            let (cx, cy) = ch.rect.center();
            let dx = cx - nx;
            let dy = (cy - ny) * 2.5; // Weight vertical distance more strongly for line selection
            let dist = dx * dx + dy * dy;
            if dist < best_dist {
                best_dist = dist;
                best_idx = Some(i);
            }
        }
        best_idx
    }

    fn selected_text(&self) -> Option<String> {
        let sel = self.selection?;
        let chars = self.page_chars_cache.get(&sel.page_index)?;
        if chars.is_empty() {
            return None;
        }
        let (start, end) = sel.range();
        let end = end.min(chars.len() - 1);
        if start > end {
            return None;
        }
        let text: String = chars[start..=end].iter().map(|c| c.ch).collect();
        if text.is_empty() { None } else { Some(text) }
    }

    fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text() {
            let char_count = text.chars().count();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.status = format!("Copied {char_count} characters to clipboard");
            cx.notify();
        }
    }

    fn run_search(&mut self) {
        self.search_matches.clear();
        self.active_match = None;

        let Some(doc) = self.document.as_ref() else {
            return;
        };
        if self.search_query.trim().is_empty() {
            return;
        }

        self.search_matches = search_document(doc, &self.search_query);
        if !self.search_matches.is_empty() {
            self.active_match = Some(0);
            self.status = format!("Found {} matches", self.search_matches.len());
        } else {
            self.status = format!("No matches for \"{}\"", self.search_query);
        }
    }

    fn step_search(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_matches.is_empty() {
            return;
        }
        let len = self.search_matches.len() as isize;
        let current = self.active_match.unwrap_or(0) as isize;
        let next = (current + delta).rem_euclid(len) as usize;
        self.active_match = Some(next);
        self.scroll_to_match(next, window, cx);
    }

    fn scroll_to_match(&mut self, match_idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.search_matches.get(match_idx).cloned() else {
            return;
        };
        self.current_page = m.page_index;
        self.sync_page_input(window, cx);
        let (_, page_h) = self.page_display_size(m.page_index);
        let match_top = m
            .rects
            .first()
            .map(|r| r.top * page_h)
            .unwrap_or(0.0);
        let target_y = (self.page_y_offset(m.page_index) + match_top - 120.0).max(0.0);
        self.scroll_handle.set_offset(point(px(0.0), px(-target_y)));
        cx.notify();
    }

    fn on_page_input_event(
        &mut self,
        state: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::PressEnter { .. }) {
            let raw = state.read(cx).value().trim().to_string();
            if let Ok(page_num) = raw.parse::<usize>() {
                if !self.page_sizes.is_empty() {
                    let clamped = page_num.clamp(1, self.page_sizes.len());
                    self.jump_to_page(clamped - 1, window, cx);
                    self.focus_handle.focus(window, cx);
                }
            } else {
                self.sync_page_input(window, cx);
            }
        }
    }

    fn on_search_input_event(
        &mut self,
        state: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                self.search_query = state.read(cx).value().to_string();
                self.run_search();
                if let Some(first) = self.active_match {
                    self.scroll_to_match(first, window, cx);
                } else {
                    cx.notify();
                }
            }
            InputEvent::PressEnter { .. } => {
                self.step_search(1, window, cx);
            }
            _ => {}
        }
    }

    fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ctrl = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
        let shift = event.keystroke.modifiers.shift;
        let key = event.keystroke.key.as_str();

        // Global shortcuts that work even when an input is focused
        if ctrl {
            match key {
                "o" | "O" => {
                    self.open_pdf_dialog(window, cx);
                    return;
                }
                "f" | "F" => {
                    self.search_open = true;
                    let handle = self.search_input.focus_handle(cx);
                    handle.focus(window, cx);
                    cx.notify();
                    return;
                }
                "c" | "C" => {
                    if self.selection.is_some()
                        && !self.search_input.focus_handle(cx).is_focused(window)
                        && !self.page_input.focus_handle(cx).is_focused(window)
                    {
                        self.copy_selection(cx);
                        return;
                    }
                }
                "=" | "+" => {
                    self.change_zoom(0.1, cx);
                    return;
                }
                "-" | "_" => {
                    self.change_zoom(-0.1, cx);
                    return;
                }
                "0" => {
                    self.set_zoom(1.0, cx);
                    return;
                }
                _ => {}
            }
        }

        if key == "escape" {
            if self.search_open {
                self.search_open = false;
                self.focus_handle.focus(window, cx);
                cx.notify();
                return;
            }
            if self.selection.is_some() {
                self.selection = None;
                cx.notify();
                return;
            }
        }

        if key == "f3" {
            self.step_search(if shift { -1 } else { 1 }, window, cx);
            return;
        }

        // Skip single-key navigation when typing inside an Input
        if self.search_input.focus_handle(cx).is_focused(window)
            || self.page_input.focus_handle(cx).is_focused(window)
        {
            return;
        }

        match key {
            "left" | "pageup" | "k" => self.change_page(-1, window, cx),
            "right" | "pagedown" | "j" => self.change_page(1, window, cx),
            "home" => self.jump_to_page(0, window, cx),
            "end" => {
                if !self.page_sizes.is_empty() {
                    self.jump_to_page(self.page_sizes.len() - 1, window, cx);
                }
            }
            "+" | "=" => self.change_zoom(0.1, cx),
            "-" => self.change_zoom(-0.1, cx),
            _ => {}
        }
    }

    fn render_overlay_rect(rect: NormRect, page_w: f32, page_h: f32, color: u32) -> Div {
        div()
            .absolute()
            .left(px(rect.left * page_w))
            .top(px(rect.top * page_h))
            .w(px((rect.width * page_w).max(2.0)))
            .h(px((rect.height * page_h).max(2.0)))
            .bg(rgba(color))
    }
}

impl Render for PdfViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_current_page_from_scroll(window, cx);
        self.ensure_lazy_pages_rendered();

        let zoom_label = format!("{:.0}%", self.zoom * 100.0);
        let bucket = self.zoom_bucket();
        let page_count = self.page_sizes.len();
        let has_selection = self.selection.is_some();

        let document_name = self
            .pdf_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "No document".into());

        let search_count_label = if self.search_query.trim().is_empty() {
            String::new()
        } else if self.search_matches.is_empty() {
            "0 / 0".to_string()
        } else {
            format!(
                "{} / {}",
                self.active_match.unwrap_or(0) + 1,
                self.search_matches.len()
            )
        };

        // Pre-collect active selection rects per page
        let mut selection_rects: Vec<NormRect> = Vec::new();
        let selection_page = self.selection.map(|s| s.page_index);
        if let Some(sel) = self.selection {
            if let Some(chars) = self.page_chars_cache.get(&sel.page_index) {
                if !chars.is_empty() {
                    let (start, end) = sel.range();
                    let end = end.min(chars.len() - 1);
                    if start <= end {
                        selection_rects = chars[start..=end].iter().map(|c| c.rect).collect();
                    }
                }
            }
        }

        div()
            .id("root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(BACKGROUND))
            .text_color(rgb(TEXT))
            // TOP TOOLBAR
            .child(
                div()
                    .h(px(58.0))
                    .w_full()
                    .px_5()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(rgb(PANEL))
                    .border_b_1()
                    .border_color(rgb(SURFACE))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .text_color(rgb(ACCENT))
                                    .font_weight(FontWeight::BOLD)
                                    .child("RUST PDF"),
                            )
                            .child(
                                div()
                                    .text_color(rgb(MUTED))
                                    .text_sm()
                                    .child(document_name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            // OPEN
                            .child(
                                div()
                                    .id("open-pdf")
                                    .px_4()
                                    .py_2()
                                    .rounded(px(4.0))
                                    .bg(rgb(ACCENT))
                                    .text_color(rgb(BACKGROUND))
                                    .font_weight(FontWeight::BOLD)
                                    .text_sm()
                                    .cursor_pointer()
                                    .child("Open PDF")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_pdf_dialog(window, cx);
                                    })),
                            )
                            // SEARCH TOGGLE
                            .child(
                                div()
                                    .id("toggle-search")
                                    .px_3()
                                    .py_2()
                                    .bg(rgb(if self.search_open { SURFACE_HOVER } else { SURFACE }))
                                    .rounded(px(4.0))
                                    .text_sm()
                                    .cursor_pointer()
                                    .child("Search")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.search_open = !this.search_open;
                                        if this.search_open {
                                            this.search_input.focus_handle(cx).focus(window, cx);
                                        } else {
                                            this.focus_handle.focus(window, cx);
                                        }
                                        cx.notify();
                                    })),
                            )
                            // COPY SELECTION
                            .when(has_selection, |el| {
                                el.child(
                                    div()
                                        .id("copy-selection")
                                        .px_3()
                                        .py_2()
                                        .bg(rgb(SURFACE))
                                        .rounded(px(4.0))
                                        .text_sm()
                                        .text_color(rgb(ACCENT))
                                        .cursor_pointer()
                                        .child("Copy")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.copy_selection(cx);
                                        })),
                                )
                            })
                            // ZOOM OUT
                            .child(
                                div()
                                    .id("zoom-out")
                                    .px_3()
                                    .py_2()
                                    .bg(rgb(SURFACE))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .child("−")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.change_zoom(-0.1, cx);
                                    })),
                            )
                            // ZOOM LABEL
                            .child(div().w(px(55.0)).text_center().text_sm().child(zoom_label))
                            // ZOOM IN
                            .child(
                                div()
                                    .id("zoom-in")
                                    .px_3()
                                    .py_2()
                                    .bg(rgb(SURFACE))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .child("+")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.change_zoom(0.1, cx);
                                    })),
                            ),
                    ),
            )
            // MAIN CONTENT
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    // SIDEBAR WITH REAL THUMBNAILS
                    .child(
                        div()
                            .w(px(220.0))
                            .h_full()
                            .flex()
                            .flex_col()
                            .bg(rgb(PANEL))
                            .border_r_1()
                            .border_color(rgb(SURFACE))
                            .p_3()
                            .gap_3()
                            .child(
                                div()
                                    .text_color(rgb(MUTED))
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .child("THUMBNAILS"),
                            )
                            .child(
                                div()
                                    .id("thumbnail-scroll")
                                    .flex_1()
                                    .w_full()
                                    .min_h_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(THUMB_GAP))
                                    .overflow_y_scroll()
                                    .track_scroll(&self.thumb_scroll_handle)
                                    .children((0..page_count).map(|i| {
                                        let size = self.page_sizes[i];
                                        let aspect = size.height_pts / size.width_pts;
                                        let thumb_h = (THUMB_WIDTH * aspect).clamp(60.0, 260.0);
                                        let is_current = i == self.current_page;
                                        let thumb_path = self.thumb_cache.get(&i).cloned();

                                        div()
                                            .id(("thumb", i))
                                            .w_full()
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .gap_1()
                                            .p_1()
                                            .rounded(px(6.0))
                                            .bg(rgb(if is_current { SURFACE_HOVER } else { PANEL }))
                                            .border_1()
                                            .border_color(rgb(if is_current { ACCENT } else { SURFACE }))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.jump_to_page(i, window, cx);
                                            }))
                                            .child(if let Some(path) = thumb_path {
                                                img(path)
                                                    .w(px(THUMB_WIDTH))
                                                    .h(px(thumb_h))
                                                    .into_any_element()
                                            } else {
                                                div()
                                                    .w(px(THUMB_WIDTH))
                                                    .h(px(thumb_h))
                                                    .bg(rgb(SURFACE))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_xs()
                                                    .text_color(rgb(MUTED))
                                                    .child(format!("Page {}", i + 1))
                                                    .into_any_element()
                                            })
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(rgb(if is_current { ACCENT } else { MUTED }))
                                                    .child(format!("{}", i + 1)),
                                            )
                                    })),
                            ),
                    )
                    // PDF VIEWER
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .bg(rgb(BACKGROUND))
                            // VIEWER HEADER WITH PAGE JUMP INPUT
                            .child(
                                div()
                                    .h(px(48.0))
                                    .w_full()
                                    .px_5()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .border_b_1()
                                    .border_color(rgb(SURFACE))
                                    .child(
                                        div().text_sm().text_color(rgb(MUTED)).child("PDF VIEWER"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .id("viewer-prev-page")
                                                    .px_3()
                                                    .py_1()
                                                    .bg(rgb(SURFACE))
                                                    .rounded(px(4.0))
                                                    .cursor_pointer()
                                                    .child("‹")
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.change_page(-1, window, cx);
                                                    })),
                                            )
                                            .child(
                                                div()
                                                    .w(px(64.0))
                                                    .child(Input::new(&self.page_input)),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .text_color(rgb(MUTED))
                                                    .child(format!("/ {page_count}")),
                                            )
                                            .child(
                                                div()
                                                    .id("viewer-next-page")
                                                    .px_3()
                                                    .py_1()
                                                    .bg(rgb(SURFACE))
                                                    .rounded(px(4.0))
                                                    .cursor_pointer()
                                                    .child("›")
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.change_page(1, window, cx);
                                                    })),
                                            ),
                                    ),
                            )
                            // CTRL+F SEARCH BAR
                            .when(self.search_open, |el| {
                                el.child(
                                    div()
                                        .w_full()
                                        .px_5()
                                        .py_2()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_3()
                                        .bg(rgb(PANEL))
                                        .border_b_1()
                                        .border_color(rgb(SURFACE))
                                        .child(
                                            div()
                                                .flex_1()
                                                .max_w(px(360.0))
                                                .child(Input::new(&self.search_input)),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(rgb(MUTED))
                                                        .child(search_count_label),
                                                )
                                                .child(
                                                    div()
                                                        .id("search-prev")
                                                        .px_2()
                                                        .py_1()
                                                        .bg(rgb(SURFACE))
                                                        .rounded(px(4.0))
                                                        .text_xs()
                                                        .cursor_pointer()
                                                        .child("Prev")
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            this.step_search(-1, window, cx);
                                                        })),
                                                )
                                                .child(
                                                    div()
                                                        .id("search-next")
                                                        .px_2()
                                                        .py_1()
                                                        .bg(rgb(SURFACE))
                                                        .rounded(px(4.0))
                                                        .text_xs()
                                                        .cursor_pointer()
                                                        .child("Next")
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            this.step_search(1, window, cx);
                                                        })),
                                                )
                                                .child(
                                                    div()
                                                        .id("search-close")
                                                        .px_2()
                                                        .py_1()
                                                        .bg(rgb(SURFACE))
                                                        .rounded(px(4.0))
                                                        .text_xs()
                                                        .cursor_pointer()
                                                        .child("✕")
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            this.search_open = false;
                                                            this.focus_handle.focus(window, cx);
                                                            cx.notify();
                                                        })),
                                                ),
                                        ),
                                )
                            })
                            // CONTINUOUS SCROLL PAGE CONTENT
                            .child(
                                div()
                                    .id("page-scroll")
                                    .flex_1()
                                    .w_full()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.scroll_handle)
                                    .child(if page_count > 0 {
                                        div()
                                            .w_full()
                                            .py(px(VIEWER_PADDING))
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .gap(px(PAGE_GAP))
                                            .children((0..page_count).map(|i| {
                                                let (w_px, h_px) = self.page_display_size(i);
                                                let page_image = self.page_cache.get(&(i, bucket)).cloned();

                                                // Gather search highlights for this page
                                                let mut match_overlays: Vec<(NormRect, bool)> = Vec::new();
                                                for (m_idx, m) in self.search_matches.iter().enumerate() {
                                                    if m.page_index == i {
                                                        let is_active = self.active_match == Some(m_idx);
                                                        for r in &m.rects {
                                                            match_overlays.push((*r, is_active));
                                                        }
                                                    }
                                                }

                                                let page_sel_rects = if selection_page == Some(i) {
                                                    selection_rects.clone()
                                                } else {
                                                    Vec::new()
                                                };

                                                div()
                                                    .id(("page", i))
                                                    .relative()
                                                    .w(px(w_px))
                                                    .h(px(h_px))
                                                    .bg(rgb(0xFFFFFF))
                                                    .border_1()
                                                    .border_color(rgb(BORDER))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                                            this.focus_handle.focus(window, cx);
                                                            if let Some((nx, ny)) =
                                                                this.point_to_norm_on_page(i, event.position)
                                                            {
                                                                if let Some(chars) = this.ensure_page_chars(i) {
                                                                    if let Some(idx) =
                                                                        Self::nearest_char_index(chars, nx, ny)
                                                                    {
                                                                        this.selection = Some(TextSelection {
                                                                            page_index: i,
                                                                            anchor_char: idx,
                                                                            focus_char: idx,
                                                                        });
                                                                        this.is_selecting = true;
                                                                        cx.notify();
                                                                    }
                                                                }
                                                            }
                                                        }),
                                                    )
                                                    .on_mouse_move(cx.listener(
                                                        move |this, event: &MouseMoveEvent, _, cx| {
                                                            if !this.is_selecting {
                                                                return;
                                                            }
                                                            if let Some(sel) = this.selection {
                                                                if sel.page_index != i {
                                                                    return;
                                                                }
                                                                if let Some((nx, ny)) =
                                                                    this.point_to_norm_on_page(i, event.position)
                                                                {
                                                                    if let Some(chars) =
                                                                        this.page_chars_cache.get(&i)
                                                                    {
                                                                        if let Some(idx) =
                                                                            Self::nearest_char_index(chars, nx, ny)
                                                                        {
                                                                            if sel.focus_char != idx {
                                                                                this.selection = Some(TextSelection {
                                                                                    focus_char: idx,
                                                                                    ..sel
                                                                                });
                                                                                cx.notify();
                                                                            }
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        },
                                                    ))
                                                    .on_mouse_up(
                                                        MouseButton::Left,
                                                        cx.listener(|this, _, _, _| {
                                                            this.is_selecting = false;
                                                        }),
                                                    )
                                                    .child(if let Some(path) = page_image {
                                                        img(path)
                                                            .w(px(w_px))
                                                            .h(px(h_px))
                                                            .into_any_element()
                                                    } else {
                                                        div()
                                                            .size_full()
                                                            .bg(rgb(SURFACE))
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .text_sm()
                                                            .text_color(rgb(MUTED))
                                                            .child(format!("Loading page {}...", i + 1))
                                                            .into_any_element()
                                                    })
                                                    // Text selection highlights
                                                    .children(page_sel_rects.into_iter().map(|r| {
                                                        Self::render_overlay_rect(r, w_px, h_px, 0x4A90E255)
                                                    }))
                                                    // Search match highlights
                                                    .children(match_overlays.into_iter().map(|(r, active)| {
                                                        let color = if active { 0xE5A34B88 } else { 0xE5A34B3A };
                                                        Self::render_overlay_rect(r, w_px, h_px, color)
                                                    }))
                                            }))
                                            .into_any_element()
                                    } else {
                                        div()
                                            .size_full()
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .justify_center()
                                            .gap_3()
                                            .p_8()
                                            .child(
                                                div()
                                                    .text_2xl()
                                                    .text_color(rgb(ACCENT))
                                                    .child("RUST PDF"),
                                            )
                                            .child(
                                                div()
                                                    .text_color(rgb(MUTED))
                                                    .child("No document opened"),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .text_color(rgb(MUTED))
                                                    .child("Click Open PDF or press Ctrl+O to begin reading"),
                                            )
                                            .into_any_element()
                                    }),
                            ),
                    ),
            )
            // BOTTOM STATUS BAR
            .child(
                div()
                    .h(px(30.0))
                    .w_full()
                    .px_4()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(rgb(PANEL))
                    .border_t_1()
                    .border_color(rgb(SURFACE))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(self.status.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child("Ctrl+O Open • Ctrl+F Search • Ctrl+C Copy • ←/→ Page • +/- Zoom"),
                    ),
            )
    }
}

fn main() {
    application().with_assets(assets::Assets).run(|cx| {
        init(cx);

        open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| PdfViewer::new(window, cx))
        })
        .expect("Failed to open PDF Viewer");
    });
}
