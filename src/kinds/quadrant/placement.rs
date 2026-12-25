//! The search of a place for each label. The marks never move, so their names go around them: beside, above, below, then
//! further away with a leader. Marks close to each other first try to share two columns.

use std::cmp::Ordering;

use super::labels::{CLUSTER_RADIUS, Label, Mark, Spot, neighbours};
use super::language::Corner;
use crate::geometry::{Point, Rect, Side};

const LONGEST_LEADER: f64 = 192.0;
/// The length of leader that a narrower text is worth: closer to its mark, it is easier to read on two lines.
const BROKEN: f64 = 48.0;
/// Marks whose distance is at most this one share two columns.
const NEIGHBOURS: f64 = 80.0;
/// How far the columns stand from the marks, the distance between their rows, and how much they move up or down. The
/// best values come first.
const AWAY: [f64; 6] = [0.0, 24.0, 48.0, 96.0, 144.0, 216.0];
const PITCHES: [f64; 5] = [72.0, 64.0, 56.0, 48.0, 42.0];
const SHIFTS: [f64; 9] = [0.0, -8.0, 8.0, -16.0, 16.0, -24.0, 24.0, -32.0, 32.0];

/// How many placements a search tries, and how many it keeps for a group.
const EFFORT: usize = 200;
const COLUMNS_KEPT: usize = 100;

/// The places left to the labels that go together: one for a mark, several for a group. The best ones come first.
type Places = Vec<Vec<Label>>;

/// A label for each spot, or nothing when they do not all find a place. `room` is what each quarter leaves to them.
pub fn place(marks: &[Mark], spots: &[Spot], room: impl Fn(Corner) -> Rect) -> Option<Vec<Label>> {
    let board = Board { marks, spots, room };
    let alone: Vec<Places> = (0..spots.len()).map(|spot| board.places(spot)).collect();
    let together = board.groups().into_iter().flat_map(|group| match board.group_places(&group, &alone) {
        shared if shared.is_empty() => group.iter().map(|&spot| alone[spot].clone()).collect(),
        shared => vec![shared],
    });
    search(&together.collect::<Vec<_>>()).or_else(|| search(&alone))
}

struct Board<'a, Room: Fn(Corner) -> Rect> {
    marks: &'a [Mark<'a>],
    spots: &'a [Spot],
    room: Room,
}

impl<Room: Fn(Corner) -> Rect> Board<'_, Room> {
    /// The first mark of a spot, which is the only one outside of a cluster.
    fn mark(&self, spot: usize) -> &Mark<'_> {
        &self.marks[self.spots[spot].marks[0]]
    }

    fn room(&self, spot: usize) -> Rect {
        (self.room)(self.mark(spot).corner())
    }

    fn fits(&self, label: &Label) -> bool {
        let mut others = (0..self.spots.len()).filter(|&spot| spot != label.spot);
        label.is_inside(self.room(label.spot))
            && !others.any(|spot| match self.spots[spot].outline(self.marks) {
                Some(outline) => label.covers_cluster(outline),
                None => label.covers(self.mark(spot)),
            })
    }

    /// Where a label can go when it stands alone.
    fn places(&self, spot: usize) -> Places {
        let (mark, room) = (self.mark(spot), self.room(spot));
        // First towards the middle of the quarter.
        let is_left = mark.at.x <= room.center().x;
        let beside = if is_left { [Side::Right, Side::Left] } else { [Side::Left, Side::Right] };
        let texts = &self.spots[spot].texts;
        let labels: Vec<Label> = if self.spots[spot].is_list() {
            let cluster = self.spots[spot].outline(self.marks).map(|outline| (outline, CLUSTER_RADIUS));
            let (outline, radius) = cluster.unwrap_or((mark.area(), mark.reach()));
            let gaps = (0..=20).map(|step| 24.0 + 8.0 * f64::from(step));
            let places = gaps.flat_map(|gap| beside.map(|side| (gap, side)));
            places.filter_map(|(gap, side)| Label::along(outline, radius, spot, &texts[0], side, gap, room)).collect()
        } else {
            let sides = [beside[0], beside[1], Side::Top, Side::Bottom];
            let near = sides.map(|side| (side, mark.beside(side), 0.0));
            let distances = (0..=17).map(|step| 44.0 + 8.0 * f64::from(step));
            let offsets = [0.0].into_iter().chain((2..=12).flat_map(|step| [-8.0, 8.0].map(|by| by * f64::from(step))));
            let far = distances.flat_map(|distance| offsets.clone().map(move |offset| (distance, offset)));
            let far =
                sides.into_iter().flat_map(|side| far.clone().map(move |(distance, offset)| (side, distance, offset)));
            let candidates: Vec<_> = near.into_iter().chain(far).collect();
            let around = |(broken, text)| {
                let label = move |&(side, distance, offset)| Label::around(mark, spot, text, side, distance, offset);
                candidates.iter().filter_map(label).map(move |label| (label.length() + BROKEN * broken as f64, label))
            };
            let mut labels: Vec<(f64, Label)> = texts.iter().enumerate().flat_map(around).collect();
            labels.retain(|(_, label)| label.length() <= LONGEST_LEADER);
            labels.sort_by(|(a, _), (b, _)| a.total_cmp(b));
            labels.into_iter().map(|(_, label)| label).collect()
        };
        labels.into_iter().filter(|label| self.fits(label)).map(|label| vec![label]).collect()
    }

    /// The marks that are close to each other. A list stays alone.
    fn groups(&self) -> Vec<Vec<usize>> {
        let (lists, single): (Vec<_>, Vec<_>) = (0..self.spots.len()).partition(|&spot| self.spots[spot].is_list());
        let marks: Vec<&Mark> = single.iter().map(|&spot| self.mark(spot)).collect();
        let groups = neighbours(&marks, NEIGHBOURS).into_iter();
        let groups = groups.map(|group| group.into_iter().map(|rank| single[rank]).collect());
        groups.chain(lists.into_iter().map(|list| vec![list])).collect()
    }

    /// The places of a group: every label beside its mark, or all of them in two columns, on both sides of the marks.
    fn group_places(&self, group: &[usize], alone: &[Places]) -> Places {
        let is_one_line = |&spot: &usize| self.spots[spot].texts[0].lines.len() == 1;
        if group.len() < 3 || !group.iter().all(is_one_line) {
            return Vec::new();
        }
        let near = |&spot: &usize| alone[spot].iter().filter(|place| place[0].leader.is_none()).cloned().collect();
        let mut found: Places = search(&group.iter().map(near).collect::<Vec<_>>()).into_iter().collect();

        let mut across = group.to_vec();
        across.sort_by(|&a, &b| by_height(self.mark(a).at, self.mark(b).at));
        let height = |rank: usize| self.mark(across[rank]).at.y;
        let middle = f64::midpoint(height((group.len() - 1) / 2), height(group.len() / 2));
        across.sort_by(|&a, &b| self.mark(a).at.x.total_cmp(&self.mark(b).at.x));
        let mut splits: Vec<usize> = (0..=group.len()).collect();
        splits.sort_by_key(|&left| (2 * left).abs_diff(group.len()));
        for left in splits {
            let (left, right) = across.split_at(left);
            let rows = PITCHES.iter().flat_map(|&pitch| SHIFTS.map(|shift| (pitch, middle + shift)));
            for (away, (pitch, middle)) in AWAY.iter().flat_map(|&away| rows.clone().map(move |rows| (away, rows))) {
                let Some(mut labels) = self.column(left, Side::Left, away, pitch, middle) else { continue };
                let Some(right) = self.column(right, Side::Right, away, pitch, middle) else { continue };
                labels.extend(right);
                if !(1..labels.len()).any(|i| labels[..i].iter().any(|other| other.clashes(&labels[i]))) {
                    found.push(labels);
                }
                if found.len() == COLUMNS_KEPT {
                    return found;
                }
            }
        }
        found
    }

    /// Aligns the labels of some marks on their `side`, in rows `pitch` apart around a `middle`.
    fn column(&self, spots: &[usize], side: Side, away: f64, pitch: f64, middle: f64) -> Option<Vec<Label>> {
        let sign = side.step().0 as f64;
        let reach = |&spot: &usize| sign * self.mark(spot).at.x + self.mark(spot).beside(side);
        let edge = spots.iter().map(reach).fold(f64::MIN, f64::max) + away;
        let mut spots = spots.to_vec();
        spots.sort_by(|&a, &b| by_height(self.mark(a).at, self.mark(b).at));
        // The leaders run in parallel, half of them up and the others down: the first ones to turn are the closest.
        let half = spots.len() / 2;
        let (up, down) = spots.split_at_mut(half);
        let slant = |spot: usize, slope: f64| self.mark(spot).at.y + slope * sign * self.mark(spot).at.x;
        up.sort_by(|&a, &b| slant(a, 1.0).total_cmp(&slant(b, 1.0)));
        down.sort_by(|&a, &b| slant(a, -1.0).total_cmp(&slant(b, -1.0)));
        let first = middle - pitch * (spots.len() as f64 - 1.0) / 2.0;
        let label = |(row, &spot): (usize, &usize)| {
            let (mark, text) = (self.mark(spot), &self.spots[spot].texts[0]);
            let offset = first + pitch * row as f64 - mark.at.y;
            Label::around(mark, spot, text, side, edge - sign * mark.at.x, offset).filter(|label| self.fits(label))
        };
        spots.iter().enumerate().map(label).collect()
    }
}

fn by_height(a: Point, b: Point) -> Ordering {
    a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x))
}

/// Takes a place in each list, so that none clashes with another.
fn search(lists: &[Places]) -> Option<Vec<Label>> {
    let open = lists.iter().enumerate().map(|(list, places)| (list, places.iter().collect())).collect();
    let mut chosen = settle(open, &mut { EFFORT })?;
    // The first ones to choose did not know the others: some can now have a better place.
    for turn in 0..chosen.len() {
        let (list, _) = chosen[turn];
        let others = || chosen.iter().filter(|(other, _)| *other != list);
        let is_free = |place: &&Vec<Label>| others().all(|(_, other)| !clash(place, other));
        chosen[turn].1 = lists[list].iter().find(is_free).unwrap_or(chosen[turn].1);
    }
    Some(chosen.into_iter().flat_map(|(_, place)| place).cloned().collect())
}

fn clash(a: &[Label], b: &[Label]) -> bool {
    a.iter().any(|a| b.iter().any(|b| a.clashes(b)))
}

/// The lists that still have to choose, by their rank, with the places that remain to them.
type Open<'a> = Vec<(usize, Vec<&'a Vec<Label>>)>;

/// Starts with the list that has the fewest places left, and goes back when another one has none.
fn settle<'a>(mut open: Open<'a>, effort: &mut usize) -> Option<Vec<(usize, &'a Vec<Label>)>> {
    let Some(next) = (0..open.len()).min_by_key(|&next| open[next].1.len()) else { return Some(Vec::new()) };
    let (list, places) = open.remove(next);
    for place in places {
        *effort = effort.checked_sub(1)?;
        let free = |places: &[&'a Vec<Label>]| places.iter().copied().filter(|other| !clash(place, other)).collect();
        let left: Open = open.iter().map(|(list, places)| (*list, free(places))).collect();
        if left.iter().any(|(_, places)| places.is_empty()) {
            continue;
        }
        if let Some(mut chosen) = settle(left, effort) {
            chosen.push((list, place));
            return Some(chosen);
        }
    }
    None
}
