//! Keyboard movement on the map (`docs/slint.md` › Accessibility and languages, Tab order: «arrows go to the
//! neighbouring rectangle that way»): the interface reports the arrow, the app picks the rectangle here, on the layout,
//! as it hit-tests.

use crate::geom::Rect;
use crate::layout::{MapRect, RectKind};

/// The way an arrow key points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// The rectangle of `rects` next to `rects[from]` that way, as an index; `None` at the map's edge. Of the rectangles
/// wholly past that edge, those facing it (sharing some of its span across the move) come first, then the nearest,
/// then the one whose middle is closest across, as Windows' own spatial movement. A folder's frame (the Folders style)
/// is only a backdrop, as for the hit-test.
pub fn neighbour(rects: &[MapRect], from: usize, direction: Direction) -> Option<usize> {
    let origin = rects.get(from)?.rect;
    rects
        .iter()
        .enumerate()
        .filter(|&(index, r)| index != from && r.kind != RectKind::Frame && !r.rect.is_empty())
        .filter_map(|(index, r)| score(&origin, &r.rect, direction).map(|score| (score, index)))
        .min()
        .map(|(_, index)| index)
}

/// How far `to` is from `from` that way: (not facing it, the gap along the move, twice the distance between the middles
/// across it); `None` when `to` is not wholly past `from`'s edge.
fn score(from: &Rect, to: &Rect, direction: Direction) -> Option<(bool, i64, i64)> {
    let (gap, across) = match direction {
        Direction::Right => (to.x0 - from.x1, Axis::Y),
        Direction::Left => (from.x0 - to.x1, Axis::Y),
        Direction::Down => (to.y0 - from.y1, Axis::X),
        Direction::Up => (from.y0 - to.y1, Axis::X),
    };
    if gap < 0 {
        return None;
    }
    let ((a0, a1), (b0, b1)) = match across {
        Axis::X => ((from.x0, from.x1), (to.x0, to.x1)),
        Axis::Y => ((from.y0, from.y1), (to.y0, to.y1)),
    };
    let facing = b0 < a1 && a0 < b1;
    let middles = (i64::from(b0) + i64::from(b1) - i64::from(a0) - i64::from(a1)).abs();
    Some((!facing, i64::from(gap), middles))
}

/// The axis across a move.
enum Axis {
    X,
    Y,
}

#[cfg(test)]
mod tests {
    use super::{Direction, neighbour};
    use crate::geom::Rect;
    use crate::layout::{MapRect, RectKind};

    fn file(x0: i32, y0: i32, x1: i32, y1: i32) -> MapRect {
        MapRect {
            rect: Rect::new(x0, y0, x1, y1),
            entry: 0,
            category: 0,
            shade: 0,
            mtime: 0,
            depth: 1,
            kind: RectKind::File,
        }
    }

    /// A 2 × 2 grid of 10 px squares, then a wide one under them.
    ///
    /// ```text
    /// 0 1
    /// 2 3
    ///  4
    /// ```
    fn grid() -> Vec<MapRect> {
        vec![
            file(0, 0, 10, 10),
            file(10, 0, 20, 10),
            file(0, 10, 10, 20),
            file(10, 10, 20, 20),
            file(0, 20, 20, 30),
        ]
    }

    #[test]
    fn each_arrow_goes_to_the_rectangle_that_way() {
        let rects = grid();
        assert_eq!(neighbour(&rects, 0, Direction::Right), Some(1));
        assert_eq!(neighbour(&rects, 1, Direction::Left), Some(0));
        assert_eq!(neighbour(&rects, 0, Direction::Down), Some(2));
        assert_eq!(neighbour(&rects, 3, Direction::Up), Some(1));
        assert_eq!(neighbour(&rects, 3, Direction::Down), Some(4));
    }

    #[test]
    fn at_the_maps_edge_there_is_none() {
        let rects = grid();
        assert_eq!(neighbour(&rects, 0, Direction::Left), None);
        assert_eq!(neighbour(&rects, 0, Direction::Up), None);
        assert_eq!(neighbour(&rects, 4, Direction::Down), None);
    }

    /// From the wide one, up goes to the square whose middle is nearest its own (a tie keeps the first drawn).
    #[test]
    fn of_those_facing_it_the_nearest_middle_wins() {
        let mut rects = grid();
        rects[4] = file(5, 20, 20, 30);
        assert_eq!(neighbour(&rects, 4, Direction::Up), Some(3));
    }

    /// A nearer rectangle that does not face it loses to a farther one that does.
    #[test]
    fn a_facing_rectangle_wins_over_a_nearer_one_aside() {
        let rects = vec![
            file(0, 0, 10, 10),
            file(12, 20, 20, 30),
            file(40, 0, 50, 10),
        ];
        assert_eq!(neighbour(&rects, 0, Direction::Right), Some(2));
    }

    #[test]
    fn a_frame_is_never_the_neighbour() {
        let mut rects = grid();
        rects[1].kind = RectKind::Frame;
        assert_eq!(
            neighbour(&rects, 0, Direction::Right),
            Some(3),
            "the square aside, not the frame"
        );
    }
}
