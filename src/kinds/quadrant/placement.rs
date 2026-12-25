//! The search of a place for each label. The marks never move, so their names go around them: beside, above, below, then
//! further away with a leader.

use super::labels::{CLUSTER_RADIUS, Label, Mark, Spot};
use super::language::Corner;
use crate::geometry::{Rect, Side};

const LONGEST_LEADER: f64 = 192.0;
/// What a place costs. A name is best level with its mark, on its side, then above or below it, then further away with a
/// leader. A short one is better than a name on two lines, and a long one is worse: it costs the square of its length.
const VERTICAL: f64 = 8.0;
const LEADER: f64 = 1.0 / 64.0;
const BENT: f64 = 24.0;
const UNEVEN: f64 = 24.0;
const BROKEN: f64 = 64.0;
/// Level with a mark that is not its own, a name would suggest that both items have the same value.
const MISLEADING: f64 = 96.0;
const LEVEL: f64 = 12.0;

/// How many placements a search tries before it gives up, and how many times it then improves the one it found.
const EFFORT: usize = 200;
const ROUNDS: usize = 8;

/// A place for a label, and what it costs to the reader.
struct Place {
    label: Label,
    cost: f64,
}

/// The places left to a label. The best ones come first.
type Places = Vec<Place>;

/// A label for each spot, or nothing when they do not all find a place. `room` is what each quarter leaves to them.
pub fn place(marks: &[Mark], spots: &[Spot], room: impl Fn(Corner) -> Rect) -> Option<Vec<Label>> {
    let board = Board { marks, spots, room };
    let lists: Vec<Places> = (0..spots.len()).map(|spot| board.places(spot)).collect();
    let open = lists.iter().enumerate().map(|(list, places)| (list, places.iter().collect())).collect();
    let mut found = settle(open, &mut { EFFORT })?;
    found.sort_by_key(|(list, _)| *list);
    let chosen = improve(found.into_iter().map(|(_, place)| place).collect(), &lists);
    Some(chosen.into_iter().map(|place| place.label.clone()).collect())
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

    fn is_level_with_another(&self, spot: usize, y: f64) -> bool {
        let quarter = self.mark(spot).corner();
        let mut others = self.marks.iter().enumerate().filter(|(rank, _)| !self.spots[spot].marks.contains(rank));
        others.any(|(_, mark)| mark.corner() == quarter && (mark.at.y - y).abs() < LEVEL)
    }

    /// Where a label can go when it stands alone.
    fn places(&self, spot: usize) -> Places {
        let (mark, room) = (self.mark(spot), self.room(spot));
        // First towards the middle of the quarter.
        let is_left = mark.at.x <= room.center().x;
        let beside = if is_left { [Side::Right, Side::Left] } else { [Side::Left, Side::Right] };
        let texts = &self.spots[spot].texts;
        let mut places: Places = if self.spots[spot].is_list() {
            let cluster = self.spots[spot].outline(self.marks).map(|outline| (outline, CLUSTER_RADIUS));
            let (outline, radius) = cluster.unwrap_or((mark.area(), mark.reach()));
            let gaps = (0..=20).map(|step| 24.0 + 8.0 * f64::from(step));
            let places = gaps.flat_map(|gap| beside.map(|side| (gap, side)));
            let label = |(gap, side)| Label::along(outline, radius, spot, &texts[0], side, gap, room);
            places.filter_map(label).map(|label| Place { cost: label.length(), label }).collect()
        } else {
            let sides = [beside[0], beside[1], Side::Top, Side::Bottom];
            // Beside a mark that has a close neighbour, a name could be the one of either.
            let near = sides.into_iter().filter(|_| !mark.is_crowded).map(|side| (side, mark.beside(side), 0.0));
            let distances = (0..=17).map(|step| 44.0 + 8.0 * f64::from(step));
            let offsets = [0.0].into_iter().chain((2..=12).flat_map(|step| [-8.0, 8.0].map(|by| by * f64::from(step))));
            let far = distances.flat_map(|distance| offsets.clone().map(move |offset| (distance, offset)));
            let far =
                sides.into_iter().flat_map(|side| far.clone().map(move |(distance, offset)| (side, distance, offset)));
            let candidates: Vec<_> = near.chain(far).collect();
            let around = |(broken, text)| {
                candidates.iter().filter_map(move |&(side, distance, offset)| {
                    let label = Label::around(mark, spot, text, side, distance, offset)?;
                    let bent = if offset == 0.0 { 0.0 } else { BENT };
                    let direction = match side {
                        Side::Top | Side::Bottom => VERTICAL + bent,
                        _ if offset == 0.0 => 0.0,
                        _ if self.is_level_with_another(spot, mark.at.y + offset) => bent + MISLEADING,
                        _ => bent + UNEVEN,
                    };
                    let cost = LEADER * label.length().powi(2) + direction + BROKEN * broken as f64;
                    (label.length() <= LONGEST_LEADER).then_some(Place { label, cost })
                })
            };
            texts.iter().enumerate().flat_map(around).collect()
        };
        places.retain(|place| self.fits(&place.label));
        places.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        places
    }
}

/// The lists that still have to choose, by their rank, with the places that remain to them.
type Open<'a> = Vec<(usize, Vec<&'a Place>)>;

/// Starts with the list that has the fewest places left, and goes back when another one has none.
fn settle<'a>(mut open: Open<'a>, effort: &mut usize) -> Option<Vec<(usize, &'a Place)>> {
    let Some(next) = (0..open.len()).min_by_key(|&next| open[next].1.len()) else { return Some(Vec::new()) };
    let (list, places) = open.remove(next);
    for place in places {
        *effort = effort.checked_sub(1)?;
        let is_free = |other: &&Place| !place.label.clashes(&other.label);
        let free = |places: &[&'a Place]| places.iter().copied().filter(is_free).collect();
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

/// Gives better places to the labels, one at a time, as long as those in the way lose less by moving.
fn improve<'a>(mut chosen: Vec<&'a Place>, lists: &'a [Places]) -> Vec<&'a Place> {
    for _ in 0..ROUNDS {
        let mut is_better = false;
        for list in 0..lists.len() {
            let current = chosen[list].cost;
            let better = lists[list].iter().take_while(|place| place.cost < current);
            if let Some(next) = better.filter_map(|place| make_room(&chosen, lists, list, place)).next() {
                chosen = next;
                is_better = true;
            }
        }
        if !is_better {
            break;
        }
    }
    chosen
}

/// Puts a label at a `place`, and those in its way where they are free. Nothing when they lose more than it gains.
fn make_room<'a>(chosen: &[&'a Place], lists: &'a [Places], list: usize, place: &'a Place) -> Option<Vec<&'a Place>> {
    let is_moved = |other: usize| other != list && chosen[other].label.clashes(&place.label);
    let mut placed: Vec<(usize, &Place)> = vec![(list, place)];
    placed.extend(chosen.iter().copied().enumerate().filter(|&(other, _)| other != list && !is_moved(other)));
    let mut gain = chosen[list].cost - place.cost;
    for other in (0..chosen.len()).filter(|&other| is_moved(other)) {
        let affordable = lists[other].iter().take_while(|next| next.cost < chosen[other].cost + gain);
        let is_free = |next: &&Place| placed.iter().all(|(_, taken)| !taken.label.clashes(&next.label));
        let next = affordable.into_iter().find(is_free)?;
        gain -= next.cost - chosen[other].cost;
        placed.push((other, next));
    }
    placed.sort_by_key(|(list, _)| *list);
    Some(placed.into_iter().map(|(_, place)| place).collect())
}
