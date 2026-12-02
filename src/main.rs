mod pdf_doc;

use gpui_kit::{
    component::input::{Input, InputEvent, InputState},
    prelude::FluentBuilder,
    *,
};
use pdf_doc::{
    NormRect, PDFIUM_MUTEX, PageChar, PageSize, RenderResult, RenderWorker, SearchMatch,
    collect_page_sizes, extract_page_chars, get_pdfium, search_document,
};
use pdfium_render::prelude::PdfDocument;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
    time::Duration,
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
const THUMB_EXTRA_H: f32 = 28.0;
const MAX_CACHED_PAGES: usize = 48;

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

    // Background render worker & in-memory caches
    worker: RenderWorker,
    page_cache: HashMap<(usize, u32), Arc<RenderImage>>,
    thumb_cache: HashMap<usize, Arc<RenderImage>>,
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

    // Zoom debounce
    zoom_generation: u64,
    is_zooming: bool,
    _zoom_task: Option<Task<()>>,

    _subscriptions: Vec<Subscription>,
    _render_task: Task<()>,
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

        let (worker, signal) = RenderWorker::spawn();
        let _render_task = cx.spawn(async move |this, cx| {
            loop {
                signal.wait().await;
                let ok = this
                    .update(cx, |viewer, cx| {
                        viewer.collect_rendered_images(cx);
                    })
                    .is_ok();
                if !ok {
                    break;
                }
            }
        });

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
            worker,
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
            zoom_generation: 0,
            is_zooming: false,
            _zoom_task: None,
            _subscriptions: vec![page_sub, search_sub],
            _render_task,
        }
    }

    fn clear_image_caches(&mut self, cx: &mut Context<Self>) {
        for (_, img) in self.page_cache.drain() {
            cx.drop_image(img, None);
        }
        for (_, img) in self.thumb_cache.drain() {
            cx.drop_image(img, None);
        }
    }

    fn collect_rendered_images(&mut self, cx: &mut Context<Self>) {
        let results = self.worker.drain_completed();
        if results.is_empty() {
            return;
        }

        let target_bucket = self.zoom_bucket();
        let mut changed = false;
        for item in results {
            match item {
                RenderResult::Page {
                    doc_id,
                    page_index,
                    zoom_bucket,
                    image,
                } if doc_id == self.doc_id && zoom_bucket == target_bucket => {
                    if let Some(old) = self.page_cache.insert((page_index, zoom_bucket), image) {
                        cx.drop_image(old, None);
                    }
                    changed = true;
                }
                RenderResult::Page { image, .. } => {
                    cx.drop_image(image, None);
                }
                RenderResult::Thumb {
                    doc_id,
                    page_index,
                    image,
                } if doc_id == self.doc_id => {
                    if let Some(old) = self.thumb_cache.insert(page_index, image) {
                        cx.drop_image(old, None);
                    }
                    changed = true;
                }
                RenderResult::Thumb { image, .. } => {
                    cx.drop_image(image, None);
                }
            }
        }

        if self.page_cache.len() > MAX_CACHED_PAGES {
            let cur = self.current_page;
            let mut keys: Vec<(usize, u32)> = self.page_cache.keys().copied().collect();
            keys.sort_by_key(|&(idx, b)| {
                let wrong_zoom = if b == target_bucket { 0usize } else { 10_000 };
                wrong_zoom + idx.abs_diff(cur)
            });
            for key in keys.into_iter().skip(MAX_CACHED_PAGES) {
                if let Some(old) = self.page_cache.remove(&key) {
                    cx.drop_image(old, None);
                }
            }
        }

        if changed {
            cx.notify();
        }
    }

    fn render_zoom(&self) -> f32 {
        if self.zoom <= 1.05 {
            1.0
        } else if self.zoom <= 1.55 {
            1.5
        } else if self.zoom <= 2.25 {
            2.2
        } else {
            2.8
        }
    }

    fn zoom_bucket(&self) -> u32 {
        (self.render_zoom() * 100.0).round() as u32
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

    fn thumb_image_height(&self, page_index: usize) -> f32 {
        let size = self.page_sizes[page_index];
        let aspect = size.height_pts / size.width_pts;
        (THUMB_WIDTH * aspect).clamp(60.0, 260.0)
    }

    fn thumb_card_height(&self, page_index: usize) -> f32 {
        self.thumb_image_height(page_index) + THUMB_EXTRA_H
    }

    fn thumb_y_offset(&self, page_index: usize) -> f32 {
        let mut y = 0.0;
        for i in 0..page_index.min(self.page_sizes.len()) {
            y += self.thumb_card_height(i) + THUMB_GAP;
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

        let doc = {
            let _guard = PDFIUM_MUTEX.lock().unwrap();
            match pdfium.load_pdf_from_file(&path, None) {
                Ok(d) => d,
                Err(err) => {
                    self.status = format!("Failed to open PDF: {err}");
                    return;
                }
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
        self.is_zooming = false;
        self.zoom_generation += 1;
        self._zoom_task = None;
        self.clear_image_caches(cx);
        self.page_chars_cache.clear();
        self.search_matches.clear();
        self.active_match = None;
        self.selection = None;
        self.is_selecting = false;

        self.worker.set_document(self.doc_id, path.clone());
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

        let thumb_y = self.thumb_y_offset(target);
        let current_thumb_scroll: f32 = (-self.thumb_scroll_handle.offset().y).max(px(0.0)).into();
        let thumb_vp_h: f32 = self.thumb_scroll_handle.bounds().size.height.into();
        if thumb_vp_h > 0.0
            && (thumb_y < current_thumb_scroll
                || thumb_y > current_thumb_scroll + thumb_vp_h - 140.0)
        {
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

        let old_offset = self.scroll_handle.offset();
        let old_scroll_x: f32 = (-old_offset.x).max(px(0.0)).into();
        let old_scroll_y: f32 = (-old_offset.y).max(px(0.0)).into();
        let ratio = clamped / old_zoom;
        self.zoom = clamped;
        self.scroll_handle.set_offset(point(
            px(-(old_scroll_x * ratio)),
            px(-(old_scroll_y * ratio)),
        ));

        self.zoom_generation += 1;
        let zoom_gen = self.zoom_generation;
        self.is_zooming = true;
        self._zoom_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            _ = this.update(cx, |viewer, cx| {
                if viewer.zoom_generation == zoom_gen {
                    viewer.is_zooming = false;
                    cx.notify();
                }
            });
        }));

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
            } else if found_any {
                break;
            }
            y = bottom + PAGE_GAP;
        }

        if !found_any {
            let p = self.current_page.min(self.page_sizes.len() - 1);
            (p.saturating_sub(1), (p + 2).min(self.page_sizes.len() - 1))
        } else {
            (
                first.saturating_sub(1),
                (last + 2).min(self.page_sizes.len() - 1),
            )
        }
    }

    fn visible_thumb_range(&self) -> (usize, usize) {
        if self.page_sizes.is_empty() {
            return (0, 0);
        }
        let scroll_y: f32 = (-self.thumb_scroll_handle.offset().y).max(px(0.0)).into();
        let viewport_h: f32 = {
            let h: f32 = self.thumb_scroll_handle.bounds().size.height.into();
            if h > 10.0 { h } else { 700.0 }
        };

        let mut y = 0.0;
        let mut first = self.page_sizes.len() - 1;
        let mut last = 0;
        let mut found_any = false;

        for i in 0..self.page_sizes.len() {
            let h = self.thumb_card_height(i);
            let bottom = y + h;
            if bottom >= scroll_y && y <= scroll_y + viewport_h {
                if !found_any {
                    first = i;
                    found_any = true;
                }
                last = i;
            } else if found_any {
                break;
            }
            y = bottom + THUMB_GAP;
        }

        if !found_any {
            let p = self.current_page.min(self.page_sizes.len() - 1);
            (p.saturating_sub(3), (p + 5).min(self.page_sizes.len() - 1))
        } else {
            (
                first.saturating_sub(3),
                (last + 3).min(self.page_sizes.len() - 1),
            )
        }
    }

    fn schedule_visible_renders(&self, vis_range: (usize, usize), thumb_range: (usize, usize)) {
        if self.page_sizes.is_empty() {
            return;
        }

        let bucket = self.zoom_bucket();
        let render_zoom = self.render_zoom();
        let (vis_first, vis_last) = vis_range;
        let wanted_pages: Vec<(usize, u32, i32)> = if self.is_zooming {
            Vec::new()
        } else {
            let mut pages: Vec<(usize, u32, i32)> = (vis_first..=vis_last)
                .filter(|&i| !self.page_cache.contains_key(&(i, bucket)))
                .map(|i| {
                    let w_px = self.page_sizes[i].width_pts * BASE_SCALE * render_zoom;
                    (i, bucket, w_px.round().max(100.0) as i32)
                })
                .collect();
            pages.sort_by_key(|&(i, _, _)| i.abs_diff(self.current_page));
            pages
        };

        let (t_first, t_last) = thumb_range;
        let t_center = (t_first + t_last) / 2;
        let mut wanted_thumbs: Vec<(usize, i32)> = (t_first..=t_last)
            .filter(|i| !self.thumb_cache.contains_key(i))
            .map(|i| (i, THUMB_WIDTH as i32))
            .collect();
        wanted_thumbs.sort_by_key(|&(i, _)| i.abs_diff(t_center));

        self.worker
            .update_requests(self.doc_id, bucket, wanted_pages, wanted_thumbs);
    }

    fn fallback_page_image(&self, page_index: usize, bucket: u32) -> Option<Arc<RenderImage>> {
        if let Some(exact) = self.page_cache.get(&(page_index, bucket)) {
            return Some(Arc::clone(exact));
        }
        let mut best: Option<(u32, Arc<RenderImage>)> = None;
        for (&(idx, b), img) in &self.page_cache {
            if idx == page_index {
                let diff = b.abs_diff(bucket);
                if best.as_ref().is_none_or(|(best_diff, _)| diff < *best_diff) {
                    best = Some((diff, Arc::clone(img)));
                }
            }
        }
        if let Some((_, img)) = best {
            return Some(img);
        }
        self.thumb_cache.get(&page_index).cloned()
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
            let dy = (cy - ny) * 2.5;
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
        let match_top = m.rects.first().map(|r| r.top * page_h).unwrap_or(0.0);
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

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ctrl = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
        let shift = event.keystroke.modifiers.shift;
        let key = event.keystroke.key.as_str();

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

        let page_count = self.page_sizes.len();
        let vis_range = self.visible_page_range();
        let thumb_range = self.visible_thumb_range();
        self.schedule_visible_renders(vis_range, thumb_range);

        let zoom_label = format!("{:.0}%", self.zoom * 100.0);
        let bucket = self.zoom_bucket();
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

        // Virtualized page spacer heights
        let (vis_first, vis_last) = vis_range;
        let top_page_spacer: f32 = if page_count > 0 {
            (0..vis_first)
                .map(|i| self.page_display_size(i).1 + PAGE_GAP)
                .sum()
        } else {
            0.0
        };
        let bottom_page_spacer: f32 = if page_count > 0 && vis_last + 1 < page_count {
            ((vis_last + 1)..page_count)
                .map(|i| {
                    let gap = if i + 1 < page_count { PAGE_GAP } else { 0.0 };
                    self.page_display_size(i).1 + gap
                })
                .sum()
        } else {
            0.0
        };

        // Virtualized thumbnail spacer heights
        let (thumb_first, thumb_last) = thumb_range;
        let top_thumb_spacer: f32 = if page_count > 0 {
            (0..thumb_first)
                .map(|i| self.thumb_card_height(i) + THUMB_GAP)
                .sum()
        } else {
            0.0
        };
        let bottom_thumb_spacer: f32 = if page_count > 0 && thumb_last + 1 < page_count {
            ((thumb_last + 1)..page_count)
                .map(|i| {
                    let gap = if i + 1 < page_count { THUMB_GAP } else { 0.0 };
                    self.thumb_card_height(i) + gap
                })
                .sum()
        } else {
            0.0
        };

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
                            .child(
                                div()
                                    .id("toggle-search")
                                    .px_3()
                                    .py_2()
                                    .bg(rgb(if self.search_open {
                                        SURFACE_HOVER
                                    } else {
                                        SURFACE
                                    }))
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
                            .child(div().w(px(55.0)).text_center().text_sm().child(zoom_label))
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
                    // VIRTUALIZED THUMBNAIL SIDEBAR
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
                                    .overflow_y_scroll()
                                    .track_scroll(&self.thumb_scroll_handle)
                                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                                    .when(page_count > 0, |el| {
                                        el.child(
                                            div()
                                                .w_full()
                                                .flex()
                                                .flex_col()
                                                .when(top_thumb_spacer > 0.0, |c| {
                                                    c.child(div().w_full().h(px(top_thumb_spacer)))
                                                })
                                                .children((thumb_first..=thumb_last).map(|i| {
                                                    let thumb_h = self.thumb_image_height(i);
                                                    let card_h = self.thumb_card_height(i);
                                                    let mb = if i + 1 < page_count { THUMB_GAP } else { 0.0 };
                                                    let is_current = i == self.current_page;
                                                    let thumb_img = self.thumb_cache.get(&i).cloned();

                                                    div()
                                                        .id(("thumb", i))
                                                        .w_full()
                                                        .h(px(card_h))
                                                        .mb(px(mb))
                                                        .flex()
                                                        .flex_col()
                                                        .items_center()
                                                        .gap_1()
                                                        .p_1()
                                                        .rounded(px(6.0))
                                                        .bg(rgb(if is_current {
                                                            SURFACE_HOVER
                                                        } else {
                                                            PANEL
                                                        }))
                                                        .border_1()
                                                        .border_color(rgb(if is_current {
                                                            ACCENT
                                                        } else {
                                                            SURFACE
                                                        }))
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                this.jump_to_page(i, window, cx);
                                                            },
                                                        ))
                                                        .child(if let Some(image) = thumb_img {
                                                            img(image)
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
                                                                .text_color(rgb(if is_current {
                                                                    ACCENT
                                                                } else {
                                                                    MUTED
                                                                }))
                                                                .child(format!("{}", i + 1)),
                                                        )
                                                }))
                                                .when(bottom_thumb_spacer > 0.0, |c| {
                                                    c.child(
                                                        div().w_full().h(px(bottom_thumb_spacer)),
                                                    )
                                                }),
                                        )
                                    }),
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
                            // VIRTUALIZED CONTINUOUS SCROLL PAGE CONTENT
                            .child(
                                div()
                                    .id("page-scroll")
                                    .flex_1()
                                    .w_full()
                                    .min_h_0()
                                    .overflow_scroll()
                                    .track_scroll(&self.scroll_handle)
                                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                                    .child(if page_count > 0 {
                                        div()
                                            .w_full()
                                            .py(px(VIEWER_PADDING))
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .when(top_page_spacer > 0.0, |c| {
                                                c.child(div().w_full().h(px(top_page_spacer)))
                                            })
                                            .children((vis_first..=vis_last).map(|i| {
                                                let (w_px, h_px) = self.page_display_size(i);
                                                let mb = if i + 1 < page_count { PAGE_GAP } else { 0.0 };
                                                let page_image = self.fallback_page_image(i, bucket);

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
                                                    .mb(px(mb))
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
                                                    .child(if let Some(image) = page_image {
                                                        img(image)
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
                                                    .children(page_sel_rects.into_iter().map(|r| {
                                                        Self::render_overlay_rect(r, w_px, h_px, 0x4A90E255)
                                                    }))
                                                    .children(match_overlays.into_iter().map(|(r, active)| {
                                                        let color = if active { 0xE5A34B88 } else { 0xE5A34B3A };
                                                        Self::render_overlay_rect(r, w_px, h_px, color)
                                                    }))
                                            }))
                                            .when(bottom_page_spacer > 0.0, |c| {
                                                c.child(div().w_full().h(px(bottom_page_spacer)))
                                            })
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
