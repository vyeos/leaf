//! A list that is one stop for Tab, however long it is: the arrows, Home and End
//! go through it from there, Enter presses the item with the ring, and Tab
//! goes on to what comes after the list.

use gpui::*;

/// Which item of the list has the ring. Give it to that item alone, with
/// [`crate::family::focus::control`] and `track_focus`.
pub struct ListStop {
    pub focus: FocusHandle,
    /// `None` until an arrow is pressed: the ring starts on the current item.
    pub at: Option<usize>,
}

impl ListStop {
    pub fn new(cx: &App) -> Self {
        Self { focus: cx.focus_handle().tab_index(0).tab_stop(true), at: None }
    }
}

/// Where `stroke` moves the ring to from item `at` of `count`, in a list that runs
/// down or, with `across`, to the right.
pub fn step(stroke: &Keystroke, at: usize, count: usize, across: bool) -> Option<usize> {
    if stroke.modifiers.modified() || count == 0 {
        return None;
    }
    let last = count - 1;
    match (stroke.key.as_str(), across) {
        ("up", false) | ("left", true) => Some(at.saturating_sub(1)),
        ("down", false) | ("right", true) => Some((at + 1).min(last)),
        ("home", _) => Some(0),
        ("end", _) => Some(last),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use gpui::Keystroke;

    use super::step;

    #[test]
    fn arrows_go_through_the_list_and_stop_at_its_ends() {
        let go = |keys: &'static str, at, across| step(&Keystroke::parse(keys).unwrap(), at, 5, across);
        assert_eq!((go("down", 1, false), go("up", 1, false)), (Some(2), Some(0)));
        assert_eq!((go("down", 4, false), go("up", 0, false)), (Some(4), Some(0)));
        assert_eq!((go("right", 1, true), go("left", 1, true)), (Some(2), Some(0)));
        assert_eq!((go("home", 3, true), go("end", 3, false)), (Some(0), Some(4)));
        // Not the list's: the other direction, and shortcuts.
        assert_eq!((go("right", 1, false), go("down", 1, true), go("ctrl-down", 1, false)), (None, None, None));
        assert_eq!(step(&Keystroke::parse("down").unwrap(), 0, 0, false), None);
    }
}
