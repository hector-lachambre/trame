//! Places the texts of a line beside what they name, on as few levels as possible.
//!
//! A text on the first level touches the line. The others stand further, at the end of a stem that nothing covers.

use crate::geometry::Size;

/// Between two texts of a level, and between a text and the stem of another one.
const GAP: f64 = 24.0;
const STEM_GAP: f64 = 10.0;
/// Between two levels.
const LEVEL_GAP: f64 = 14.0;
/// A text that its neighbours move by less than this part of its width still reads as centred.
const CENTRED: f64 = 0.2;
/// How many places are tried for a number of levels. The texts that need more are next to each other in a crowd.
const PATIENCE: usize = 20_000;

/// A text to place, in the order of the anchors.
#[derive(Debug, Clone, Copy)]
pub struct Item {
    /// The abscissa of what it names, where its stem goes.
    pub anchor: f64,
    /// Where its left side can go on the first level.
    pub range: (f64, f64),
    pub size: Size,
}

impl Item {
    /// Where its left side can go on this level, between the sides of the drawing.
    fn reach(&self, level: usize, (left, right): (f64, f64)) -> (f64, f64) {
        let (from, to) = if level == 0 { self.range } else { (self.anchor - self.size.width, self.anchor) };
        (from.max(left), to.min(right - self.size.width))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// Its left side.
    pub x: f64,
    pub level: usize,
    /// Between the line and its nearest side.
    pub rise: f64,
}

/// The places of the texts between these sides. Nothing when they do not fit.
pub fn place(items: &[Item], sides: (f64, f64)) -> Option<Vec<Place>> {
    let levels = (1..=items.len()).find_map(|count| {
        let mut levels = Vec::new();
        let edges = vec![Edge::Free; count];
        assign(items, sides, &edges, &mut levels, &mut { PATIENCE }).then_some(levels)
    });
    Some(settle(items, sides, &levels.unwrap_or_default())).filter(|places| places.len() == items.len())
}

/// Each text on a level of its own, above those that follow it: it fits when there is room on the right of each anchor.
pub fn stairs(items: &[Item], sides: (f64, f64)) -> Vec<Place> {
    settle(items, sides, &(0..items.len()).rev().collect::<Vec<_>>())
}

/// What stands on the right of a level so far.
#[derive(Debug, Clone, Copy)]
enum Edge {
    Free,
    Text(f64),
    Stem(f64),
}

impl Edge {
    /// The first abscissa where a text can start.
    fn for_text(self) -> f64 {
        match self {
            Self::Free => f64::NEG_INFINITY,
            Self::Text(right) => right + GAP,
            Self::Stem(at) => at + STEM_GAP,
        }
    }

    fn for_stem(self) -> f64 {
        match self {
            Self::Free => f64::NEG_INFINITY,
            Self::Text(right) => right + STEM_GAP,
            Self::Stem(at) => at,
        }
    }
}

/// Gives each remaining text the lowest level that leaves room for those that follow.
fn assign(items: &[Item], sides: (f64, f64), edges: &[Edge], levels: &mut Vec<usize>, patience: &mut usize) -> bool {
    let Some(item) = items.get(levels.len()) else { return true };
    for level in 0..edges.len() {
        if level > 0 && edges[level - 1].for_stem() > item.anchor {
            return false;
        }
        let (from, to) = item.reach(level, sides);
        let x = from.max(edges[level].for_text());
        if x > to {
            continue;
        }
        if *patience == 0 {
            return false;
        }
        *patience -= 1;
        let mut next = edges.to_vec();
        next[..level].fill(Edge::Stem(item.anchor));
        next[level] = Edge::Text(x + item.size.width);
        levels.push(level);
        if assign(items, sides, &next, levels, patience) {
            return true;
        }
        levels.pop();
    }
    false
}

/// Puts the texts of each level in the middle of their stem, or on one side of it when their neighbours are too close.
fn settle(items: &[Item], sides: (f64, f64), levels: &[usize]) -> Vec<Place> {
    let mut places = vec![Place { x: 0.0, level: 0, rise: 0.0 }; levels.len()];
    let mut rise = 0.0;
    for level in 0..=levels.iter().copied().max().unwrap_or(0) {
        // What this level holds: its texts, and the stems of the ones above.
        let held = items.iter().zip(levels).filter(|(_, at)| **at >= level);
        let row = Row::new(held.map(|(item, &at)| (item, at == level)), level, sides);
        let wished: Vec<f64> = row.slots.iter().map(Slot::center).collect();
        let centred = row.settle(&wished);
        let beside = row.slots.iter().zip(&centred).map(|(slot, x)| slot.wish(*x));
        let settled = row.settle(&beside.collect::<Vec<_>>());

        let ranks = (0..levels.len()).filter(|&item| levels[item] >= level);
        for (item, x) in ranks.zip(settled).filter(|(item, _)| levels[*item] == level) {
            places[item] = Place { x, level, rise };
        }
        let heights = items.iter().zip(levels).filter(|(_, at)| **at == level).map(|(item, _)| item.size.height);
        rise += heights.fold(0.0, f64::max) + LEVEL_GAP;
    }
    places
}

/// A text of a level, or a stem that goes through it.
struct Slot {
    anchor: f64,
    width: f64,
    is_text: bool,
    /// Where its left side can go.
    range: (f64, f64),
    /// Whether it can only touch a stem, and not stay along a period.
    has_stem: bool,
}

impl Slot {
    fn center(&self) -> f64 {
        if self.has_stem { self.anchor - self.width / 2.0 } else { f64::midpoint(self.range.0, self.range.1) }
    }

    /// Where it should be once its neighbours have moved it here.
    fn wish(&self, x: f64) -> f64 {
        let shift = x - self.center();
        if !self.has_stem || shift.abs() <= CENTRED * self.width {
            x
        } else if shift > 0.0 {
            self.anchor
        } else {
            self.anchor - self.width
        }
    }
}

/// What a level holds from left to right.
struct Row {
    slots: Vec<Slot>,
    /// Where each one starts when they all touch: without these offsets, they only have to stay in order.
    offsets: Vec<f64>,
    limits: Vec<(f64, f64)>,
}

impl Row {
    fn new<'i>(items: impl Iterator<Item = (&'i Item, bool)>, level: usize, sides: (f64, f64)) -> Self {
        let slot = |(item, is_text): (&Item, bool)| {
            let Item { anchor, size, .. } = *item;
            if !is_text {
                return Slot { anchor, width: 0.0, is_text, range: (anchor, anchor), has_stem: true };
            }
            let has_stem = level > 0 || item.range == (anchor - size.width, anchor);
            Slot { anchor, width: size.width, is_text, range: item.reach(level, sides), has_stem }
        };
        let slots: Vec<Slot> = items.map(slot).collect();
        let mut offsets = vec![0.0; slots.len()];
        for (at, pair) in slots.windows(2).enumerate() {
            let gap = match (pair[0].is_text, pair[1].is_text) {
                (true, true) => GAP,
                (false, false) => 0.0,
                _ => STEM_GAP,
            };
            offsets[at + 1] = offsets[at] + pair[0].width + gap;
        }
        let ranges = slots.iter().zip(&offsets).map(|(slot, offset)| (slot.range.0 - offset, slot.range.1 - offset));
        let mut limits: Vec<(f64, f64)> = ranges.collect();
        for at in 1..limits.len() {
            limits[at].0 = limits[at].0.max(limits[at - 1].0);
        }
        for at in (1..limits.len()).rev() {
            limits[at - 1].1 = limits[at - 1].1.min(limits[at].1);
        }
        Self { slots, offsets, limits }
    }

    /// The left sides that are the closest to these, where nothing touches.
    fn settle(&self, wished: &[f64]) -> Vec<f64> {
        let wished: Vec<f64> = wished.iter().zip(&self.offsets).map(|(x, offset)| x - offset).collect();
        let settled = in_order(&wished).into_iter().zip(&self.limits).zip(&self.offsets);
        settled.map(|((x, (from, to)), offset)| x.min(*to).max(*from) + offset).collect()
    }
}

/// The increasing values that are the closest to these: neighbours in the wrong order share their mean.
fn in_order(wished: &[f64]) -> Vec<f64> {
    let mut blocks: Vec<(f64, usize)> = Vec::new();
    for &value in wished {
        let mut block = (value, 1);
        while let Some((sum, count)) = blocks.pop_if(|(sum, count)| *sum / *count as f64 > block.0 / block.1 as f64) {
            block = (block.0 + sum, block.1 + count);
        }
        blocks.push(block);
    }
    blocks.into_iter().flat_map(|(sum, count)| std::iter::repeat_n(sum / count as f64, count)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDES: (f64, f64) = (0.0, 1000.0);

    fn text(anchor: f64, width: f64) -> Item {
        Item { anchor, range: (anchor - width, anchor), size: Size { width, height: 40.0 } }
    }

    fn placed(items: &[Item]) -> Vec<(f64, usize)> {
        place(items, SIDES).unwrap().into_iter().map(|place| (place.x, place.level)).collect()
    }

    #[test]
    fn texts_are_centred_until_they_touch() {
        assert_eq!(placed(&[text(100.0, 100.0), text(500.0, 100.0)]), [(50.0, 0), (450.0, 0)]);
        // 80 between the anchors, 124 between the texts: each one goes on its side.
        assert_eq!(placed(&[text(400.0, 100.0), text(480.0, 100.0)]), [(300.0, 0), (480.0, 0)]);
        assert_eq!(placed(&[text(10.0, 100.0), text(990.0, 100.0)]), [(10.0, 0), (890.0, 0)]);
    }

    #[test]
    fn a_text_goes_up_when_there_is_no_room() {
        let three = placed(&[text(400.0, 200.0), text(440.0, 200.0), text(480.0, 200.0)]);
        assert_eq!(three.iter().map(|place| place.1).max(), Some(1), "{three:?}");
    }

    #[test]
    fn values_in_the_wrong_order_share_their_mean() {
        assert_eq!(in_order(&[1.0, 5.0, 3.0, 4.0, 9.0]), [1.0, 4.0, 4.0, 4.0, 9.0]);
    }
}
