//! Utility: the grid Windows has its icons in, on one screen. A folder on the desktop takes one cell of it, like an icon.
use crate::{rect, Rect};

/// In pixels of the desktop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lattice {
    pub cell: (f32, f32),
    /// The picture in a cell.
    pub icon: f32,
    /// Where one of the cells begins.
    from: (f32, f32),
    area: Rect,
}
/// How far below the top of its cell an icon is.
const ABOVE: f32 = 2.0;
impl Lattice {
    /// `icons`: where the pictures of all of them are. Those on this screen tell how the grid lies; without any it begins in
    /// the corner of `area`, the part that windows may use.
    pub fn new(cell: (f32, f32), icon: f32, icons: &[(f32, f32)], area: Rect) -> Lattice {
        let icon = icon.min(cell.0 * 0.92);
        let own = icons.iter().find(|p| area.contains(p.0, p.1));
        let from = own.map_or((area.x, area.y), |p| (p.0 - ((cell.0 - icon) / 2.0).floor(), p.1 - ABOVE));
        Lattice { cell, icon, from, area }
    }
    /// The cell whose icon is at this place.
    pub fn of(&self, (x, y): (f32, f32)) -> Rect {
        rect(x - ((self.cell.0 - self.icon) / 2.0).floor(), y - ABOVE, self.cell.0, self.cell.1)
    }
    /// How many cells there are, and where the first one is.
    fn span(&self) -> ((usize, usize), (f32, f32)) {
        let axis = |from: f32, cell: f32, start: f32, room: f32| {
            // An icon may stick out by a pixel or two, as Windows has them.
            let first = from + ((start - from - 3.0) / cell).ceil() * cell;
            (((start + room + 3.0 - first) / cell).floor().max(1.0) as usize, first)
        };
        let (x, y) = (axis(self.from.0, self.cell.0, self.area.x, self.area.w), axis(self.from.1, self.cell.1, self.area.y, self.area.h));
        ((x.0, y.0), (x.1, y.1))
    }
    fn at(&self, col: usize, row: usize) -> Rect {
        let first = self.span().1;
        rect(first.0 + col as f32 * self.cell.0, first.1 + row as f32 * self.cell.1, self.cell.0, self.cell.1)
    }
    /// The cell something lies in for the most part.
    pub fn near(&self, r: Rect) -> Rect {
        let ((cols, rows), first) = self.span();
        let n = |at: f32, from: f32, cell: f32, most: usize| (((at - from) / cell).round().max(0.0) as usize).min(most - 1);
        self.at(n(r.cx() - self.cell.0 / 2.0, first.0, self.cell.0, cols), n(r.cy() - self.cell.1 / 2.0, first.1, self.cell.1, rows))
    }
    /// The free cell that is nearest to `to`, or without that the first one, going down as Windows does. `taken`: what lies there.
    pub fn free(&self, taken: &[Rect], to: Option<Rect>) -> Option<Rect> {
        let ((cols, rows), _) = self.span();
        let open = (0..cols).flat_map(|c| (0..rows).map(move |r| (c, r))).map(|(c, r)| self.at(c, r)).filter(|c| !taken.iter().any(|t| covers(*c, *t)));
        match to {
            None => open.into_iter().next(),
            Some(to) => open.min_by(|a, b| far(*a, to).total_cmp(&far(*b, to))),
        }
    }
}
fn far(a: Rect, b: Rect) -> f32 {
    (a.cx() - b.cx()).hypot(a.cy() - b.cy())
}
/// Do these two share more than an edge?
pub fn covers(a: Rect, b: Rect) -> bool {
    let (w, h) = (a.right().min(b.right()) - a.x.max(b.x), a.bottom().min(b.bottom()) - a.y.max(b.y));
    w > 6.0 && h > 6.0
}

#[cfg(test)]
mod tests {
    use super::*;
    /// As Windows told it on a real desktop: cells of 76 × 99, icons of 48 at 14, 2.
    fn real(icons: &[(f32, f32)]) -> Lattice {
        Lattice::new((76.0, 99.0), 48.0, icons, rect(0.0, 0.0, 1920.0, 1032.0))
    }
    #[test]
    fn a_folder_takes_the_cell_of_an_icon() {
        let icons = [(14.0, 2.0), (14.0, 101.0), (90.0, 2.0), (1230.0, 2.0)];
        let g = real(&icons);
        assert_eq!(g.of(icons[1]), rect(0.0, 99.0, 76.0, 99.0));
        assert_eq!(g.near(rect(70.0, 20.0, 76.0, 99.0)), rect(76.0, 0.0, 76.0, 99.0));
        for i in icons {
            assert_eq!(g.near(g.of(i)), g.of(i), "it stays where it was");
        }
    }
    #[test]
    fn the_next_free_cell_is_found() {
        let g = real(&[(14.0, 2.0)]);
        let taken = [rect(0.0, 0.0, 76.0, 99.0), rect(0.0, 99.0, 76.0, 99.0)];
        assert_eq!(g.free(&taken, None), Some(rect(0.0, 198.0, 76.0, 99.0)));
        assert_eq!(g.free(&taken, Some(taken[0])), Some(rect(76.0, 0.0, 76.0, 99.0)));
        assert_eq!(g.free(&[rect(0.0, 0.0, 1920.0, 1080.0)], None), None);
    }
    #[test]
    fn it_never_leaves_the_screen() {
        for area in [rect(0.0, 0.0, 1920.0, 1032.0), rect(-2560.0, 40.0, 2560.0, 1400.0), rect(1920.0, 0.0, 1080.0, 1880.0)] {
            for cell in [(76.0, 99.0), (114.0, 150.0)] {
                let g = Lattice::new(cell, cell.0 * 0.63, &[], area);
                for (x, y) in [(-9999.0, -9999.0), (9999.0, 9999.0), (area.cx(), area.cy())] {
                    let r = g.near(rect(x, y, cell.0, cell.1));
                    assert!(r.x >= area.x - 3.0 && r.y >= area.y - 3.0 && r.right() <= area.right() + 3.0 && r.bottom() <= area.bottom() + 3.0, "{r:?} in {area:?}");
                }
            }
        }
    }
}
