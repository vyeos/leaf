//! The engine's scheduling, and the engine as a window uses it.

use super::*;
use crate::pdf::{
    Raster, TileKey,
    fixtures::{self, TestPdf},
};

static CALM: AtomicBool = AtomicBool::new(false);

fn raster(page: usize) -> Raster {
    Raster { page, w: 1224, h: 3168 }
}

/// The three tiles of a page, one above the other.
fn tiles(page: usize) -> Vec<TileKey> {
    raster(page).tiles_in(raster(page).rect()).collect()
}

fn thumb(page: usize) -> Raster {
    Raster { page, w: 100, h: 130 }
}

fn state(plan: Plan) -> State {
    let window = WindowState { id: 1, plan: Plan::default(), in_flight: None, ready: Vec::new(), signal: WakeSignal::new() };
    let mut state = State { windows: vec![window], ..State::default() };
    state.windows[0].set_plan(plan);
    state
}

fn subject(task: Option<Task>) -> Subject {
    match task {
        Some(Task::Draw { subject, .. }) => subject,
        _ => panic!("not a drawing"),
    }
}

#[test]
fn what_is_on_screen_comes_first() {
    let mut s = state(Plan {
        visible: tiles(0)[..2].to_vec(),
        previews: vec![thumb(0)],
        thumbs: vec![thumb(3)],
        ahead: tiles(1),
        ..Plan::default()
    });
    assert_eq!(subject(s.next(false)), Subject::Tiles(tiles(0)[..2].to_vec()));
    assert_eq!(subject(s.next(false)), Subject::Thumb(thumb(0)));
    assert_eq!(subject(s.next(false)), Subject::Thumb(thumb(3)));
    assert_eq!(subject(s.next(false)), Subject::Tiles(tiles(1)));
    assert!(s.next(false).is_none());
}

#[test]
fn slow_pages_show_a_preview_then_one_tile_at_a_time() {
    let mut s = state(Plan { visible: tiles(0), previews: vec![thumb(0)], ..Plan::default() });
    assert_eq!(subject(s.next(true)), Subject::Thumb(thumb(0)));
    assert_eq!(subject(s.next(true)), Subject::Tiles(vec![tiles(0)[0]]));
    assert_eq!(subject(s.next(true)), Subject::Tiles(vec![tiles(0)[1]]));
}

/// Previews of the pages to come help a scroll that goes on, not a jump.
#[test]
fn a_jump_does_not_wait_for_the_pages_after_it() {
    let plan = |scrolling| Plan { visible: tiles(0)[..1].to_vec(), previews: vec![thumb(1)], scrolling, ..Plan::default() };
    let (tile, preview) = (Subject::Tiles(tiles(0)[..1].to_vec()), Subject::Thumb(thumb(1)));
    let mut jumped = state(plan(false));
    assert_eq!([subject(jumped.next(true)), subject(jumped.next(true))], [tile.clone(), preview.clone()]);
    let mut scrolling = state(plan(true));
    assert_eq!([subject(scrolling.next(true)), subject(scrolling.next(true))], [preview, tile]);
}

#[test]
fn what_is_under_way_is_not_drawn_twice() {
    let mut s = state(Plan { visible: tiles(0), ..Plan::default() });
    subject(s.next(false));
    // The next frame asks for the same, as it can't know yet.
    assert!(!s.windows[0].set_plan(Plan { visible: tiles(0), ..Plan::default() }));
    assert!(s.next(false).is_none());
}

#[test]
fn what_was_scrolled_past_is_given_up() {
    let mut s = state(Plan { visible: tiles(0), ..Plan::default() });
    subject(s.next(false));
    assert!(s.windows[0].set_plan(Plan { visible: tiles(9), ..Plan::default() }));
    assert!(s.windows[0].in_flight.as_ref().unwrap().cancel);
}

#[test]
fn drawing_ahead_gives_way_to_the_screen() {
    let mut s = state(Plan { ahead: tiles(1), ..Plan::default() });
    subject(s.next(false));
    // Still only ahead: it goes on.
    assert!(!s.windows[0].set_plan(Plan { ahead: tiles(1), ..Plan::default() }));
    assert!(s.windows[0].set_plan(Plan { visible: tiles(0), ahead: tiles(1), ..Plan::default() }));

    // Scrolled into view: it goes on, whatever else is missing.
    let mut s = state(Plan { ahead: tiles(1), ..Plan::default() });
    subject(s.next(false));
    let both = [tiles(1), tiles(2)].concat();
    assert!(!s.windows[0].set_plan(Plan { visible: both, ..Plan::default() }));
    assert_eq!(subject(s.next(false)), Subject::Tiles(tiles(2)));
}

#[test]
fn far_apart_tiles_are_drawn_apart() {
    // Four tiles, one above the other.
    let long = Raster { page: 0, w: 1224, h: 4200 };
    let [top, middle, _, bottom] = long.tiles_in(long.rect()).collect::<Vec<_>>()[..] else { panic!() };
    let mut list = vec![top, bottom, tiles(1)[0]];
    assert_eq!(Subject::take_tiles(&mut list, false), Subject::Tiles(vec![top]));
    let mut list = vec![middle, tiles(1)[0], top];
    assert_eq!(Subject::take_tiles(&mut list, false), Subject::Tiles(vec![middle, top]));
    assert_eq!(list, [tiles(1)[0]]);
}

fn open(pdf: TestPdf) -> Opened {
    let file = pdf.write();
    engine().open(file.0.clone(), None).wait().unwrap().unwrap()
}

/// Waits for `count` results.
fn collect(window: &WindowEngine, count: usize) -> Vec<Done> {
    let started = Instant::now();
    let mut done = Vec::new();
    while done.len() < count {
        assert!(started.elapsed() < Duration::from_secs(20), "only {} of {count}", done.len());
        std::thread::sleep(Duration::from_millis(1));
        done.extend(window.collect());
    }
    done
}

#[test]
fn a_window_gets_what_it_asked_for() {
    let opened = open(TestPdf::new().text(&["Hello there"]).page(&fixtures::busy_page()));
    assert_eq!(opened.page_sizes, [PageSize { width_pts: 612., height_pts: 792. }; 2]);
    assert!(opened.bytes > 1000);

    let (window, _signal) = engine().window();
    let plan = Plan {
        epoch: 7,
        doc: opened.doc.id(),
        visible: tiles(0),
        thumbs: vec![thumb(1)],
        chars: vec![0],
        ..Plan::default()
    };
    window.set_plan(plan);
    let done = collect(&window, 5);
    for key in tiles(0) {
        let image = done.iter().find_map(|d| match d {
            Done::Tile(k, image) if *k == key => Some(image),
            _ => None,
        });
        assert_eq!(image.unwrap().as_bytes(0).unwrap().len(), key.rect().bytes());
    }
    assert!(done.iter().any(|d| matches!(d, Done::Thumb(r, _) if *r == thumb(1))));
    assert!(done.iter().any(|d| matches!(d, Done::Chars(0, chars, _) if chars.len() == 11)));
}

#[test]
fn a_missing_page_fails_once() {
    let opened = open(TestPdf::new().text(&["One page"]));
    let (window, _signal) = engine().window();
    window.set_plan(Plan { epoch: 1, doc: opened.doc.id(), visible: tiles(5), ..Plan::default() });
    assert!(matches!(collect(&window, 1)[..], [Done::Failed(5)]));
}

#[test]
fn files_that_do_not_open() {
    let missing = engine().open("no such file.pdf".into(), None).wait().unwrap();
    assert!(matches!(missing, Err(OpenError::NotFound)));
    let file = TestPdf::new().write();
    std::fs::write(&file.0, "not a PDF").unwrap();
    let broken = engine().open(file.0.clone(), None).wait().unwrap();
    assert!(matches!(broken, Err(OpenError::Damaged)));
}

#[test]
fn a_cover_is_the_first_page_and_leaves_nothing_open() {
    let file = TestPdf::new().page(&fixtures::busy_page()).text(&["Second"]).write();
    let cover = engine().cover(file.0.clone(), 200.).wait().unwrap();
    // Another test may have wanted something meanwhile.
    let cover = match cover {
        Ok(cover) => cover,
        Err(why) => return assert_eq!(why, NoCover::Interrupted),
    };
    assert_eq!(cover.pages, 2);
    let size = cover.image.size(0);
    assert_eq!((size.width.0, size.height.0), (155, 200));
    // Closed again: the file can go.
    std::fs::remove_file(&file.0).unwrap();
    let gone = engine().cover(file.0.clone(), 200.).wait().unwrap();
    assert!(matches!(gone, Err(NoCover::Never)));
}

#[test]
fn text_is_read_into_the_index() {
    let opened = open(TestPdf::new().text(&["First page"]).text(&["Second page"]).text(&["Third"]));
    let index = Arc::new(TextIndex::new(3));
    engine().read_text(&opened.doc, &index, 1, &WakeSignal::new());
    let started = Instant::now();
    while index.missing(0).is_some() {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(1));
    }
    let texts: Vec<_> = index.unseen(|_| false).iter().map(|(_, t)| t.trim().to_string()).collect();
    assert_eq!(texts, ["First page", "Second page", "Third"]);
}

#[test]
fn the_outline_and_its_pages() {
    let pdf = TestPdf::new().text(&["a"]).text(&["b"]).bookmark("Start", 0).bookmark("End", 1);
    fixtures::with(pdf, |doc| {
        let items: Vec<_> = doc.outline().into_iter().map(|i| (i.title, i.depth, i.page_index)).collect();
        assert_eq!(items, [("Start".into(), 0, Some(0)), ("End".into(), 0, Some(1))]);
    });
}

#[test]
fn a_document_opened_afresh_is_the_same() {
    let pdf = TestPdf::new().text(&["Before", "and after"]).page(&fixtures::busy_page()).bookmark("Two", 1);
    fixtures::with(pdf, |doc| {
        let look = |doc: &mut Document| {
            let pixels = [0, 1].map(|page| {
                let mut drawing = Drawing::new(doc, raster(page), raster(page).rect(), &CALM, Vec::new(), false).unwrap();
                while !matches!(drawing.resume().unwrap(), Progress::Done) {}
                drawing.into_buffer()
            });
            (doc.page_text(0).unwrap(), doc.outline().len(), doc.page_sizes(), pixels)
        };
        let before = look(doc);
        assert!(!doc.shed(1 << 30));
        assert!(doc.shed(0));
        // Nothing was read since.
        assert!(!doc.shed(1 << 20));
        assert!(look(doc) == before);
    });
}

#[test]
fn a_document_whose_file_broke_stays_open() {
    let file = TestPdf::new().text(&["Still here"]).write();
    let path = file.0.clone();
    let doc = engine().open(path.clone(), None).wait().unwrap().unwrap().doc;
    let read = |doc: &mut Document| doc.page_text(0).unwrap();
    let before = engine().ask(&doc, read).wait().unwrap();
    std::fs::write(&path, "not a PDF any more").unwrap();
    assert_eq!(engine().ask(&doc, |doc| doc.shed(0)).wait(), Some(false));
    assert_eq!(engine().ask(&doc, read).wait().unwrap(), before);
}

#[test]
fn a_thumbnail_does_not_push_out_the_pages_being_read() {
    let pdf = (0..8).fold(TestPdf::new(), |pdf, i| pdf.text(&[&format!("Page {i}")]));
    fixtures::with(pdf, |doc| {
        let loaded = |doc: &Document| doc.loaded.iter().map(|p| p.index).collect::<Vec<_>>();
        for page in 0..4 {
            doc.page(page, false).unwrap();
        }
        doc.page(5, true).unwrap();
        doc.page(6, true).unwrap();
        assert_eq!(loaded(doc), [6, 1, 2, 3]);
        // Drawing one of them for the sidebar doesn't count as reading it.
        doc.page(1, true).unwrap();
        doc.page(2, false).unwrap();
        assert_eq!(loaded(doc), [6, 1, 3, 2]);
    });
}

/// Two pages scanned at 300 dpi are as many as stay, and a larger one stays alone.
#[test]
fn pages_with_large_pictures_are_not_all_kept() {
    let scan = |pdf: TestPdf| pdf.picture(2480, 3508);
    let pdf = (0..4).fold(TestPdf::new().text(&["Text"]), |pdf, _| scan(pdf)).picture(3400, 4600);
    fixtures::with(pdf, |doc| {
        let loaded = |doc: &Document| doc.loaded.iter().map(|p| p.index).collect::<Vec<_>>();
        doc.page(0, false).unwrap();
        doc.page(1, false).unwrap();
        assert_eq!(doc.loaded.iter().map(|p| p.bytes).collect::<Vec<_>>(), [0, 2480 * 3508 * 3]);
        doc.page(2, false).unwrap();
        assert_eq!(loaded(doc), [0, 1, 2]);
        // For the sidebar: goes with the next, and pushes out none that is read.
        doc.page(3, true).unwrap();
        assert_eq!(loaded(doc), [3, 0, 1, 2]);
        doc.page(4, false).unwrap();
        assert_eq!(loaded(doc), [2, 4]);
        // Not the one being drawn, whatever it takes.
        doc.drawing = Some(2);
        doc.page(5, false).unwrap();
        assert_eq!(loaded(doc), [2, 5]);
        doc.drawing = None;
        doc.page(1, false).unwrap();
        assert_eq!(loaded(doc), [1]);
    });
}

/// PDFium keeps none of a picture this large, so neither is it counted.
#[test]
fn a_picture_drawn_in_rows_counts_for_nothing() {
    fixtures::with(TestPdf::new().picture(4960, 7016), |doc| {
        doc.page(0, false).unwrap();
        assert_eq!(doc.loaded[0].bytes, 0);
    });
}

#[test]
fn characters_and_text_agree() {
    fixtures::with(TestPdf::new().text(&["Two lines", "of text"]), |doc| {
        let chars = doc.page_words(0).unwrap().0;
        let text: String = chars.iter().map(|c| c.ch).collect();
        assert_eq!(text, doc.page_text(0).unwrap());
        assert_eq!(text.split_whitespace().collect::<Vec<_>>(), ["Two", "lines", "of", "text"]);
        // 72 points in, and the second line below the first.
        assert!((chars[0].rect.left - 72. / 612.).abs() < 0.01);
        let o = text.find("of").unwrap();
        assert!(chars[o].rect.top > chars[0].rect.top);
    });
}

#[test]
fn characters_on_a_turned_and_cropped_page() {
    // The text starts 72 points from the left and 720 up; the crop begins at
    // 50, 100 and is 400 by 650. Turned clockwise, up becomes right.
    let pdf = TestPdf::new().text(&["Turned"]).turned(90, [50, 100, 450, 750]);
    fixtures::with(pdf, |doc| {
        assert_eq!(doc.page_sizes(), [PageSize { width_pts: 650., height_pts: 400. }]);
        let chars = doc.page_words(0).unwrap().0;
        let (first, second) = (chars[0].rect, chars[1].rect);
        assert!((first.top - 22. / 400.).abs() < 0.01, "{first:?}");
        assert!(first.left < 620. / 650. && 620. / 650. < first.left + first.width, "{first:?}");
        assert!(second.top > first.top && (second.left - first.left).abs() < 0.01, "{second:?}");
    });
}

/// Leaf's own search against PDFium's.
#[test]
fn finds_what_pdfium_finds() {
    let lines = ["The quick brown fox, the lazy dog; The", "end of the line. Other theme", "aaaa THE"];
    fixtures::with(TestPdf::new().text(&lines), |doc| {
        let text = doc.page_text(0).unwrap();
        for (query, match_case) in
            [("the", false), ("the", true), ("The end", false), ("dog; the end of", false), ("aa", false), ("line.", true)]
        {
            let ours: Vec<_> = crate::pdf::Query::new(query, match_case)
                .unwrap()
                .find_in(&text, &mut String::new())
                .iter()
                .map(|m| (m.start as i32, m.len as i32))
                .collect();
            let theirs = pdfium_find(doc, query, match_case);
            assert!(!ours.is_empty());
            assert_eq!(ours, theirs, "{query:?} in {text:?}");
        }
    });
}

fn pdfium_find(doc: &mut Document, query: &str, match_case: bool) -> Vec<(i32, i32)> {
    let wide: Vec<u16> = query.encode_utf16().chain([0]).collect();
    doc.with_page(0, |doc, page| {
        let lib = doc.library;
        let mut found = Vec::new();
        // SAFETY: a loaded page, handles closed in order, and a string ending in zero.
        unsafe {
            let text = lib.FPDFText_LoadPage(page.cast());
            let search = lib.FPDFText_FindStart(text, wide.as_ptr().cast(), match_case.into(), 0);
            while lib.FPDFText_FindNext(search) != 0 {
                found.push((lib.FPDFText_GetSchResultIndex(search), lib.FPDFText_GetSchCount(search)));
            }
            lib.FPDFText_FindClose(search);
            lib.FPDFText_ClosePage(text);
        }
        found
    })
    .unwrap()
}
