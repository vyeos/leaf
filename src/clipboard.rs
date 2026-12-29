//! Copying a picture. GPUI's own clipboard takes only text on Linux, so this
//! has its own, as Still does. Text goes through GPUI's.

use anyhow::anyhow;
use arboard::{Clipboard, Error, ImageData};
use std::sync::Mutex;

/// Kept open: on Linux what was copied lives only as long as this.
static BOARD: Mutex<Option<Clipboard>> = Mutex::new(None);

/// Copies `rgba` pixels. Not quick for a large picture: not for the UI thread.
pub fn copy(width: usize, height: usize, rgba: Vec<u8>) -> anyhow::Result<()> {
    let image = ImageData { width, height, bytes: rgba.into() };
    let mut board = BOARD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let set = |board: &mut Option<Clipboard>| -> Result<(), Error> {
        let open = match board.as_mut() {
            Some(open) => open,
            None => board.insert(Clipboard::new()?),
        };
        open.set_image(image)
    };
    set(&mut board).map_err(|err| anyhow!("Couldn't copy the area: {err}"))
}

/// Hands what was copied to the system before Leaf ends, where it can.
pub fn close() {
    if let Ok(mut board) = BOARD.lock() {
        board.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Through the system's clipboard. A machine without a screen has none.
    #[test]
    fn a_picture_arrives_as_it_was() {
        if cfg!(target_os = "linux") && std::env::var_os("DISPLAY").is_none() {
            eprintln!("no display: the clipboard wasn't tried");
            return;
        }
        let pixels = vec![1, 2, 3, 255, 4, 5, 6, 255];
        copy(2, 1, pixels.clone()).unwrap();
        // Windows can refuse a read while another app looks at the new copy.
        let back = (0..20)
            .find_map(|_| {
                let back = BOARD.lock().unwrap().as_mut().unwrap().get_image();
                back.inspect_err(|_| std::thread::sleep(std::time::Duration::from_millis(50))).ok()
            })
            .expect("the picture can be read back");
        assert_eq!((back.width, back.height, &back.bytes[..]), (2, 1, &pixels[..]));
        close();
    }
}
