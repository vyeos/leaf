//! Where a page goes on a sheet of paper.

/// Finer than this only makes more to print.
const DPI_MAX: f32 = 600.;

/// A sheet as the printer describes it, in its own pixels.
#[derive(Clone, Copy, Debug)]
pub struct Paper {
    pub dpi: (f32, f32),
    pub size: (f32, f32),
    /// The part it can print on, and where that starts.
    pub area: (f32, f32),
    pub margin: (f32, f32),
}

/// A page on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// From the corner of the printable part, in the printer's pixels.
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// The size to draw it at, at most [`DPI_MAX`].
    pub draw: (i32, i32),
    /// Turned a quarter, to lie on the paper the long way.
    pub turned: bool,
}

impl Paper {
    /// A page at its own size in the middle of the paper, or as large as fits
    /// in the part that can be printed on.
    pub fn place(&self, (w, h): (f32, f32)) -> Placed {
        let turned = (w > h) != (self.area.0 > self.area.1) && w != h;
        let (w, h) = if turned { (h, w) } else { (w, h) };
        let (w, h) = (w / 72. * self.dpi.0, h / 72. * self.dpi.1);
        let scale = (self.area.0 / w).min(self.area.1 / h).min(1.);
        let (w, h) = ((w * scale).max(1.), (h * scale).max(1.));
        let start = |paper: f32, margin: f32, area: f32, page: f32| ((paper - page) / 2. - margin).clamp(0., (area - page).max(0.));
        let draw = |len: f32, dpi: f32| (len * (DPI_MAX / dpi).min(1.)).round().max(1.) as i32;
        Placed {
            x: start(self.size.0, self.margin.0, self.area.0, w).round() as i32,
            y: start(self.size.1, self.margin.1, self.area.1, h).round() as i32,
            width: w.round() as i32,
            height: h.round() as i32,
            draw: (draw(w, self.dpi.0), draw(h, self.dpi.1)),
            turned,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A4 with margins of 5 mm.
    fn a4(dpi: f32) -> Paper {
        let mm = |v: f32| v / 25.4 * dpi;
        Paper { dpi: (dpi, dpi), size: (mm(210.), mm(297.)), area: (mm(200.), mm(287.)), margin: (mm(5.), mm(5.)) }
    }

    #[test]
    fn a_small_page_keeps_its_size_in_the_middle() {
        let paper = a4(300.);
        let p = paper.place((288., 432.));
        assert_eq!((p.width, p.height, p.turned), (1200, 1800, false));
        assert_eq!(p.draw, (1200, 1800));
        let middle = p.x as f32 + paper.margin.0 + 600.;
        assert!((middle - paper.size.0 / 2.).abs() <= 1., "{p:?}");
    }

    #[test]
    fn a_full_page_shrinks_to_what_can_be_printed_on() {
        let paper = a4(300.);
        for size in [(595., 842.), (842., 595.), (2384., 3370.)] {
            let p = paper.place(size);
            assert_eq!(p.turned, size.0 > size.1);
            assert!(p.x >= 0 && (p.x + p.width) as f32 <= paper.area.0 + 1., "{p:?}");
            assert!(p.y >= 0 && (p.y + p.height) as f32 <= paper.area.1 + 1., "{p:?}");
            assert!(p.height as f32 > paper.area.1 * 0.95, "{p:?}");
        }
    }

    #[test]
    fn fine_printers_get_no_more_than_600_dpi() {
        let p = a4(1200.).place((288., 432.));
        assert_eq!((p.width, p.draw), (4800, (2400, 3600)));
    }
}
