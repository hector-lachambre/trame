//! The order of the items in each stage: the fewest crossings, weighted by the width of what crosses.

use std::cmp::Ordering;
use std::ops::{Add, AddAssign, Sub};

use super::network::{ItemId, Network};
use crate::graph::Random;

/// How many times the stages of an order follow their neighbours.
const ROUNDS: usize = 4;
/// How many orders the search starts from: more for a small diagram, where each one takes no time.
const STARTS: (usize, usize) = (8, 500);
const EFFORT: usize = 400_000;
/// The largest quantity, once brought to a common measure.
const UNIT: f64 = 1e6;

/// What an order costs: the surface of its crossings, their number, then the nodes that leave the order of the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Cost(u128, usize, usize);

impl Add for Cost {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0, self.1 + other.1, self.2 + other.2)
    }
}

impl Sub for Cost {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(self.0 - other.0, self.1 - other.1, self.2 - other.2)
    }
}

impl AddAssign for Cost {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

/// The items that one is joined to in the next stage or in the previous one, with the width of what joins them.
type Neighbours = Vec<(ItemId, u128)>;

#[derive(Clone)]
struct Order<'a> {
    stages: Vec<Vec<ItemId>>,
    /// The place of each item in its stage.
    ranks: Vec<usize>,
    before: &'a [Neighbours],
    after: &'a [Neighbours],
    node_count: usize,
}

pub fn best(network: &Network) -> Vec<Vec<ItemId>> {
    let (before, after) = neighbours(network);
    let source = Order::new(network, &before, &after);
    let links: usize = after.iter().map(Vec::len).sum();
    let random = &mut Random(0x7361_6E6B_6579);
    // The order of the source comes first: the others have to cross less.
    let mut best = source.settled();
    for start in 0..(EFFORT / links.pow(2)).clamp(STARTS.0, STARTS.1) {
        let mut order = if start == 0 { best.1.clone() } else { source.shuffled(random) };
        for round in 0..ROUNDS {
            let settled = order.settled();
            order = settled.1.clone();
            order.sweep(round % 2 == 0);
            if settled.0 < best.0 {
                best = settled;
            }
        }
    }
    best.1.stages
}

fn neighbours(network: &Network) -> (Vec<Neighbours>, Vec<Neighbours>) {
    let largest = network.largest_stage().value();
    let mut before = vec![Neighbours::new(); network.quantities.len()];
    let mut after = before.clone();
    for flow in &network.flows {
        let width = (UNIT * flow.quantity.value() / largest).max(1.0) as u128;
        for step in flow.way.windows(2) {
            after[step[0]].push((step[1], width));
            before[step[1]].push((step[0], width));
        }
    }
    (before, after)
}

impl<'a> Order<'a> {
    fn new(network: &Network, before: &'a [Neighbours], after: &'a [Neighbours]) -> Self {
        let mut order = Self {
            stages: network.stages.clone(),
            ranks: vec![0; network.quantities.len()],
            before,
            after,
            node_count: network.node_count,
        };
        (0..order.stages.len()).for_each(|stage| order.rank(stage));
        order
    }

    fn rank(&mut self, stage: usize) {
        for (rank, &item) in self.stages[stage].iter().enumerate() {
            self.ranks[item] = rank;
        }
    }

    /// What it costs to have `upper` above `lower`, whatever stands between them.
    fn pair(&self, upper: ItemId, lower: ItemId) -> Cost {
        let is_reversed = upper > lower && upper < self.node_count;
        self.crossings(self.before, upper, lower)
            + self.crossings(self.after, upper, lower)
            + Cost(0, 0, usize::from(is_reversed))
    }

    fn crossings(&self, side: &[Neighbours], upper: ItemId, lower: ItemId) -> Cost {
        let mut cost = Cost::default();
        for &(a, width) in &side[upper] {
            for &(_, other) in side[lower].iter().filter(|(b, _)| self.ranks[a] > self.ranks[*b]) {
                cost += Cost(width * other, 1, 0);
            }
        }
        cost
    }

    fn cost(&self) -> Cost {
        let mut cost = Cost::default();
        for stage in &self.stages {
            for (rank, &lower) in stage.iter().enumerate() {
                for &upper in &stage[..rank] {
                    let is_reversed = upper > lower && upper < self.node_count;
                    cost += self.crossings(self.after, upper, lower) + Cost(0, 0, usize::from(is_reversed));
                }
            }
        }
        cost
    }

    /// Orders each stage after the middle of what its items are joined to, in the stage that was ordered just before.
    fn sweep(&mut self, is_forward: bool) {
        let count = self.stages.len();
        for step in 1..count {
            let (stage, side) = if is_forward { (step, self.before) } else { (count - 1 - step, self.after) };
            let middle = |item: ItemId| {
                let total: u128 = side[item].iter().map(|(_, width)| width).sum();
                let sum: u128 = side[item].iter().map(|&(other, width)| self.ranks[other] as u128 * width).sum();
                // An item joined to nothing on this side keeps its place.
                if total == 0 { self.ranks[item] as f64 } else { sum as f64 / total as f64 }
            };
            let mut items: Vec<(f64, ItemId)> = self.stages[stage].iter().map(|&item| (middle(item), item)).collect();
            items.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
            self.stages[stage] = items.into_iter().map(|(_, item)| item).collect();
            self.rank(stage);
        }
    }

    fn shuffled(&self, random: &mut Random) -> Self {
        let mut order = self.clone();
        for stage in 0..order.stages.len() {
            for last in (1..order.stages[stage].len()).rev() {
                order.stages[stage].swap(last, random.below(last + 1));
            }
            order.rank(stage);
        }
        order
    }

    /// Moves the items one by one, as long as one of them has a better place in its stage. Returns what is left to pay.
    fn settled(&self) -> (Cost, Self) {
        let mut order = self.clone();
        loop {
            let mut has_moved = false;
            for stage in 0..order.stages.len() {
                has_moved |= order.settle_stage(stage);
            }
            if !has_moved {
                return (order.cost(), order);
            }
        }
    }

    fn settle_stage(&mut self, stage: usize) -> bool {
        let known = std::mem::take(&mut self.stages[stage]);
        let count = known.len();
        let pairs: Vec<Vec<Cost>> =
            known.iter().map(|&upper| known.iter().map(|&lower| self.pair(upper, lower)).collect()).collect();
        let mut places: Vec<usize> = (0..count).collect();
        let mut has_moved = false;
        for (item, own) in pairs.iter().enumerate() {
            let from = places.iter().position(|&other| other == item).expect("each item has a place");
            places.remove(from);
            // The cost of the pairs that the item makes, at each place from the top.
            let mut cost: Cost = places.iter().fold(Cost::default(), |sum, &other| sum + own[other]);
            let mut costs = vec![cost];
            for &other in &places {
                cost = cost - own[other] + pairs[other][item];
                costs.push(cost);
            }
            let best = (0..count).min_by_key(|&place| (costs[place], place.abs_diff(from))).unwrap_or(from);
            has_moved |= costs[best] < costs[from];
            places.insert(best, item);
        }
        self.stages[stage] = places.into_iter().map(|place| known[place]).collect();
        self.rank(stage);
        has_moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;

    fn permutations(items: &[ItemId]) -> Vec<Vec<ItemId>> {
        if items.is_empty() {
            return vec![Vec::new()];
        }
        let with_first = |at: usize| {
            let mut others = items.to_vec();
            let first = others.remove(at);
            permutations(&others).into_iter().map(move |rest| [vec![first], rest].concat())
        };
        (0..items.len()).flat_map(with_first).collect()
    }

    /// Three stages of four nodes, joined at random.
    fn network(seed: u64) -> Network {
        let mut random = Random(seed);
        let mut source = "sankey \"T\"\n".to_owned();
        for stage in 0..3 {
            let nodes: String = (0..4).map(|node| format!("node n{stage}-{node}\n")).collect();
            source.push_str(&format!("stage s{stage} {{\n{nodes}}}\n"));
        }
        for (stage, from, to) in (0..2).flat_map(|s| (0..4).flat_map(move |a| (0..4).map(move |b| (s, a, b)))) {
            if from == to || random.below(3) == 0 {
                source.push_str(&format!("n{stage}-{from} -> n{}-{to} {}\n", stage + 1, 1 + random.below(40)));
            }
        }
        Network::new(&parser::parse(&source).unwrap())
    }

    #[test]
    fn no_other_order_is_better() {
        for seed in 0..30 {
            let network = network(seed);
            let (before, after) = neighbours(&network);
            let cost = |stages: Vec<Vec<ItemId>>| {
                let mut order = Order::new(&network, &before, &after);
                order.stages = stages;
                (0..3).for_each(|stage| order.rank(stage));
                order.cost()
            };
            let [first, second, third] = &[0, 1, 2].map(|stage| permutations(&network.stages[stage]));
            let all = first.iter().flat_map(|a| second.iter().flat_map(move |b| third.iter().map(move |c| [a, b, c])));
            let least = all.map(|stages| cost(stages.map(Vec::clone).to_vec())).min().unwrap();
            assert_eq!(cost(best(&network)), least, "seed {seed}");
        }
    }
}
