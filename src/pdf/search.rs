//! Finding text. The text of each page is read from the PDF once, by the
//! engine, into a [`TextIndex`]; searching is then plain string work that any
//! thread can do, quick enough to run on every key press.

use std::sync::{Arc, Mutex};

/// A document's text as far as it has been read, by page.
pub struct TextIndex {
    pages: Mutex<Vec<Option<Arc<str>>>>,
}

impl TextIndex {
    pub fn new(page_count: usize) -> Self {
        Self { pages: Mutex::new(vec![None; page_count]) }
    }

    pub(super) fn set(&self, page: usize, text: String) {
        if let Some(slot) = self.pages.lock().unwrap().get_mut(page) {
            *slot = Some(text.into());
        }
    }

    /// The first page without its text at or after `from`, wrapping around.
    pub(super) fn missing(&self, from: usize) -> Option<usize> {
        let pages = self.pages.lock().unwrap();
        let from = from.min(pages.len());
        let gap = |range: std::ops::Range<usize>| range.into_iter().find(|&i| pages[i].is_none());
        gap(from..pages.len()).or_else(|| gap(0..from))
    }

    /// The pages whose text is there and that `seen` doesn't have yet.
    pub fn unseen(&self, seen: impl Fn(usize) -> bool) -> Vec<(usize, Arc<str>)> {
        let pages = self.pages.lock().unwrap();
        pages.iter().enumerate().filter(|&(i, _)| !seen(i)).filter_map(|(i, t)| Some((i, t.clone()?))).collect()
    }
}

/// A match on a page: which of its characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharRange {
    pub start: u32,
    pub len: u32,
}

impl CharRange {
    pub fn range(self) -> std::ops::Range<usize> {
        self.start as usize..(self.start + self.len) as usize
    }
}

/// What to look for: words, with any white space between them, so a phrase is
/// found across the end of a line.
#[derive(Debug, PartialEq, Eq)]
pub struct Query {
    words: Vec<String>,
    match_case: bool,
}

impl Query {
    /// `None` if there is nothing to look for.
    pub fn new(text: &str, match_case: bool) -> Option<Self> {
        let mut folded = String::new();
        let words: Vec<String> = text
            .split_whitespace()
            .map(|word| {
                if match_case {
                    return word.into();
                }
                fold(word, &mut folded);
                folded.clone()
            })
            .collect();
        (!words.is_empty()).then_some(Self { words, match_case })
    }

    /// The matches in a page's text, in order. `scratch` is a buffer to reuse.
    pub fn find_in(&self, text: &str, scratch: &mut String) -> Vec<CharRange> {
        let text = if self.match_case {
            text
        } else {
            fold(text, scratch);
            scratch.as_str()
        };
        let mut found = Vec::new();
        // Where the search is, and how many characters come before that.
        let (mut at, mut chars) = (0, 0);
        while let Some(start) = text[at..].find(&self.words[0]).map(|i| at + i) {
            let Some(end) = self.end_of_match(text, start) else {
                let next = start + text[start..].chars().next().map_or(1, char::len_utf8);
                chars += count_chars(&text[at..next]);
                at = next;
                continue;
            };
            let first = chars + count_chars(&text[at..start]);
            let len = count_chars(&text[start..end]);
            found.push(CharRange { start: first, len });
            chars = first + len;
            at = end;
        }
        found
    }

    /// Where the match ends whose first word begins at `start`, if all of the
    /// words follow.
    fn end_of_match(&self, text: &str, start: usize) -> Option<usize> {
        let mut end = start + self.words[0].len();
        for word in &self.words[1..] {
            let rest = text[end..].trim_start();
            let next = text.len() - rest.len();
            if next == end || !rest.starts_with(word.as_str()) {
                return None;
            }
            end = next + word.len();
        }
        Some(end)
    }
}

fn count_chars(text: &str) -> u32 {
    text.chars().count() as u32
}

/// Writes `text` to `out` with capitals made small, one character for each.
fn fold(text: &str, out: &mut String) {
    out.clear();
    if text.is_ascii() {
        out.push_str(text);
        out.make_ascii_lowercase();
        return;
    }
    out.extend(text.chars().map(|c| {
        let mut lower = c.to_lowercase();
        match (lower.next(), lower.next()) {
            (Some(lower), None) => lower,
            // "İ" becomes two characters, which would shift the rest.
            _ => c,
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(query: &str, match_case: bool, text: &str) -> Vec<(u32, u32)> {
        let query = Query::new(query, match_case).unwrap();
        query.find_in(text, &mut String::new()).iter().map(|m| (m.start, m.len)).collect()
    }

    #[test]
    fn finds_every_match() {
        assert_eq!(find("the", false, "The other then"), [(0, 3), (5, 3), (10, 3)]);
        assert_eq!(find("the", true, "The other then"), [(5, 3), (10, 3)]);
        assert_eq!(find("aa", false, "aaaa"), [(0, 2), (2, 2)]);
        assert!(find("zebra", false, "The other then").is_empty());
    }

    #[test]
    fn phrases_go_across_lines() {
        assert_eq!(find("page  two", false, "A page \r\ntwo, page2"), [(2, 10)]);
        assert!(find("page two", false, "pagetwo").is_empty());
        // The first word also stands on its own before the match.
        assert_eq!(find("a b", false, "a a b"), [(2, 3)]);
    }

    #[test]
    fn places_count_characters_not_bytes() {
        assert_eq!(find("café", false, "« CAFÉ » café"), [(2, 4), (9, 4)]);
        assert_eq!(find("b", false, "İİb"), [(2, 1)]);
        assert_eq!(find("é", false, "ÉÉ"), [(0, 1), (1, 1)]);
    }

    #[test]
    fn nothing_to_look_for() {
        assert_eq!(Query::new("  ", false), None);
    }

    #[test]
    fn pages_are_read_from_the_current_one_on() {
        let index = TextIndex::new(4);
        assert_eq!(index.missing(2), Some(2));
        index.set(2, "c".into());
        index.set(3, "d".into());
        assert_eq!(index.missing(2), Some(0));
        assert_eq!(index.unseen(|i| i == 3).iter().map(|p| p.0).collect::<Vec<_>>(), [2]);
        index.set(0, "a".into());
        index.set(1, "b".into());
        assert_eq!(index.missing(2), None);
    }
}
