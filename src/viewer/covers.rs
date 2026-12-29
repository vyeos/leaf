//! The first pages of the recent files, for the welcome page. They are drawn
//! when it shows, one after the other, and let go once a file is open.

use super::{PdfViewer, images::GpuImage};
use crate::{
    pdf::{NoCover, engine},
    platform,
    settings::Settings,
};
use gpui::*;
use std::{collections::HashMap, path::PathBuf, rc::Rc, time::Duration};

/// Recent files on the welcome page.
pub const RECENT_SHOWN: usize = 8;
/// A cover fits in a square of this many logical pixels.
pub const COVER_ROOM: f32 = 148.;
/// How long to wait before asking again for one that gave way to something.
const AGAIN: Duration = Duration::from_millis(100);

pub struct Cover {
    pub image: Rc<GpuImage>,
    /// In logical pixels.
    pub size: (f32, f32),
    pub pages: usize,
}

#[derive(Default)]
pub struct Covers {
    /// `None` for a file without one: locked, or damaged.
    by_path: HashMap<PathBuf, Option<Cover>>,
    task: Option<Task<()>>,
}

impl Covers {
    pub fn get(&self, path: &PathBuf) -> Option<&Cover> {
        self.by_path.get(path)?.as_ref()
    }

    pub fn images(&self) -> impl Iterator<Item = &Rc<GpuImage>> {
        self.by_path.values().flatten().map(|cover| &cover.image)
    }
}

impl PdfViewer {
    /// Looks, off the UI thread, which recent files are still there, and has
    /// their covers drawn.
    pub(crate) fn check_recent(&mut self, cx: &mut Context<Self>) {
        let recent = cx.global::<Settings>().recent.clone();
        let room = COVER_ROOM * self.scale_factor;
        self.covers.task = Some(cx.spawn(async move |this, cx| {
            let looked = cx.background_executor().spawn(async move {
                let (there, missing): (Vec<_>, Vec<_>) = recent.into_iter().partition(|p| p.exists());
                let shown = there.into_iter().take(RECENT_SHOWN);
                (shown.filter(|p| platform::is_at_hand(p)).collect::<Vec<_>>(), missing)
            });
            let (at_hand, missing) = looked.await;
            let known = this.update(cx, |this, cx| {
                this.missing_recent = missing.into_iter().collect();
                cx.notify();
                at_hand.into_iter().filter(|p| !this.covers.by_path.contains_key(p)).collect::<Vec<_>>()
            });
            for path in known.unwrap_or_default() {
                let cover = loop {
                    match engine().cover(path.clone(), room).get().await {
                        Some(Err(NoCover::Interrupted)) => cx.background_executor().timer(AGAIN).await,
                        other => break other.and_then(Result::ok),
                    }
                };
                let added = this.update(cx, |this, cx| {
                    let cover = cover.map(|cover| {
                        let size = cover.image.size(0);
                        let logical = |pixels: DevicePixels| pixels.0 as f32 / this.scale_factor;
                        Cover {
                            size: (logical(size.width), logical(size.height)),
                            pages: cover.pages,
                            image: Rc::new(GpuImage::new(cover.image)),
                        }
                    });
                    this.covers.by_path.insert(path, cover);
                    cx.notify();
                });
                if added.is_err() {
                    return;
                }
            }
        }));
    }

    pub(crate) fn drop_covers(&mut self) {
        let covers = std::mem::take(&mut self.covers);
        self.free_images(covers.by_path.into_values().flatten().map(|cover| cover.image));
    }

    /// Takes a file off the welcome page, with the page and zoom kept for it.
    pub(crate) fn forget_recent(&mut self, path: &PathBuf, cx: &mut Context<Self>) {
        let settings = cx.global_mut::<Settings>();
        settings.recent.retain(|p| p != path);
        settings.docs.remove(path);
        let cover = self.covers.by_path.remove(path).flatten();
        self.free_images(cover.map(|cover| cover.image));
        self.save_soon(cx);
        // The one that takes its place wants a cover too.
        self.check_recent(cx);
        cx.notify();
    }
}
