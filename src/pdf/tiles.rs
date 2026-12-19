//! Cutting a page into tiles, so that what is drawn and kept follows the size
//! of the screen and not of the page: at 400% only the part in view exists.

/// Tiles are at least this wide and high (and less than twice that) wherever
/// the page is. GPUI packs images of up to 512 px together into textures it
/// only frees whole; a larger one gets a texture of its own, exactly as large,
/// freed the moment the tile goes.
const TILE: i32 = 1024;

/// A rectangle in a page's device pixels; `x1` and `y1` are past its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl PixelRect {
    pub fn width(&self) -> i32 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> i32 {
        self.y1 - self.y0
    }

    /// Bytes of an image this size, at four a pixel.
    pub fn bytes(&self) -> usize {
        self.width() as usize * self.height() as usize * 4
    }

    pub fn union(&self, other: &Self) -> Self {
        Self {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }
}

/// A page drawn at a size, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Raster {
    pub page: usize,
    pub w: i32,
    pub h: i32,
}

/// One tile of a [`Raster`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TileKey {
    pub raster: Raster,
    pub col: i32,
    pub row: i32,
}

fn cuts(len: i32) -> i32 {
    (len / TILE).max(1)
}

/// Where cut `k` of `n` falls along `len`.
fn cut_at(len: i32, n: i32, k: i32) -> i32 {
    (len as i64 * k as i64 / n as i64) as i32
}

impl Raster {
    pub fn new(page: usize, w: f32, h: f32) -> Self {
        Self { page, w: (w.round() as i32).max(1), h: (h.round() as i32).max(1) }
    }

    pub fn rect(&self) -> PixelRect {
        PixelRect { x0: 0, y0: 0, x1: self.w, y1: self.h }
    }

    /// The tiles that touch `area`, row by row.
    pub fn tiles_in(self, area: PixelRect) -> impl Iterator<Item = TileKey> {
        let span = move |from: i32, to: i32, len: i32| {
            let n = cuts(len);
            (0..n).filter(move |&k| cut_at(len, n, k) < to && cut_at(len, n, k + 1) > from)
        };
        span(area.y0, area.y1, self.h)
            .flat_map(move |row| span(area.x0, area.x1, self.w).map(move |col| TileKey { raster: self, col, row }))
    }
}

impl TileKey {
    pub fn rect(&self) -> PixelRect {
        let Raster { w, h, .. } = self.raster;
        let (cols, rows) = (cuts(w), cuts(h));
        PixelRect {
            x0: cut_at(w, cols, self.col),
            y0: cut_at(h, rows, self.row),
            x1: cut_at(w, cols, self.col + 1),
            y1: cut_at(h, rows, self.row + 1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_cover_a_page_once() {
        for (w, h) in [(300, 400), (1023, 1025), (1836, 2376), (4896, 6336), (19_000, 27_000)] {
            let raster = Raster { page: 0, w, h };
            let tiles: Vec<_> = raster.tiles_in(raster.rect()).collect();
            let area: i64 = tiles.iter().map(|t| t.rect().width() as i64 * t.rect().height() as i64).sum();
            assert_eq!(area, w as i64 * h as i64, "{w}x{h}");
            let all = tiles.iter().map(TileKey::rect).reduce(|a, b| a.union(&b)).unwrap();
            assert_eq!(all, raster.rect());
            for t in &tiles {
                let r = t.rect();
                assert!(r.width() < TILE * 2 && r.height() < TILE * 2);
                assert!(r.width() >= TILE.min(w) && r.height() >= TILE.min(h));
            }
        }
    }

    #[test]
    fn only_the_tiles_in_view() {
        let raster = Raster { page: 0, w: 4896, h: 6336 };
        let view = PixelRect { x0: 1300, y0: 1100, x1: 2300, y1: 2000 };
        let tiles: Vec<_> = raster.tiles_in(view).map(|t| (t.col, t.row)).collect();
        assert_eq!(tiles, [(1, 1)]);
        // Touching an edge is not being in view.
        let edge = PixelRect { x0: 0, y0: 0, x1: 1224, y1: 1056 };
        assert_eq!(raster.tiles_in(edge).count(), 1);
    }
}
