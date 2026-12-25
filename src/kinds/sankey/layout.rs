//! Where everything goes: the columns of the stages, the texts, and the ribbons between the bars.

use super::network::{FlowId, Network};
use super::ribbon::{Ribbon, Run, level_seam, seam};
use super::stack::{Extent, ports, stack};
use super::value;
use super::{BAR, HEADING_LIMIT, NAME_STEP, TEXT_GAP, TOTAL, TOTAL_GAP, scale};
use crate::geometry::{Point, Rect, Side};
use crate::model::{Diagram, NodeId};
use crate::quantity::Quantity;
use crate::shapes::ceil8;
use crate::svg::MARGIN;
use crate::text::{Fonts, GROUP_TITLE, NAME};

/// Width of the page for two stages, three, four, and what each one adds after them: a wide drawing is reduced to be read.
const WIDTHS: [f64; 3] = [1104.0, 1344.0, 1488.0];
const STAGE_WIDTH: f64 = 256.0;
const NARROWEST_PITCH: f64 = 320.0;
const NARROWEST_GUTTER: f64 = 128.0;
/// Widest line of a name beside its bar.
const OUTER_LIMIT: f64 = 192.0;
/// Past this many stages, everything between them is narrower.
const USUAL_STAGES: usize = 4;
/// Widest line of a name above its bar, up to this many stages and after them.
const INNER_LIMITS: (f64, f64) = (280.0, 200.0);
/// The narrowest place for the curves between two stages, in the same way.
const CURVES: (f64, f64) = (256.0, 208.0);
/// Between two titles, or two texts, of neighbour stages.
const COLUMN_GAP: f64 = 40.0;
/// Text above a bar that is no wider leaves its flows free to turn at once.
const NARROW_LABEL: f64 = 224.0;
const LEVEL_STEP: f64 = 16.0;
/// From the last baseline above a bar to its top, and what a line takes with its space.
pub const RISE: f64 = 16.0;
const INNER_LINE: f64 = 40.0;
/// From the top of a name of one line to the baseline of its total.
const OUTER_TEXT: f64 = 44.0;
/// Above a baseline.
const ASCENT: f64 = 17.0;
/// Clear space between a text and a ribbon.
const CLEARANCE: f64 = 5.0;
/// Clear space around the bars and the ribbons that a single curve goes past, and around their texts.
const PASSING: f64 = 16.0;
const PASSING_TEXT: f64 = 8.0;
/// The surface of an overlap that a reader sees.
const NOTICED: f64 = 64.0;

fn usual_or((usual, narrow): (f64, f64), network: &Network) -> f64 {
    if network.stages.len() > USUAL_STAGES { narrow } else { usual }
}

/// A quantity with its unit.
fn written(diagram: &Diagram, quantity: Quantity) -> String {
    let number = quantity.write(diagram.language.words());
    diagram.unit.as_ref().map_or(number.clone(), |unit| format!("{number}\u{A0}{unit}"))
}

/// The name of a node and its total.
pub struct Label {
    /// The last line above a bar is followed by the total, which can be alone on it.
    pub lines: Vec<String>,
    pub total: String,
    pub width: f64,
    /// Under the last baseline.
    descent: f64,
}

impl Label {
    fn beside(name: &str, total: String, fonts: &Fonts) -> Self {
        let lines = fonts.wrap(name, NAME, OUTER_LIMIT);
        let width = fonts.widest(&lines, NAME).max(fonts.width(&total, TOTAL));
        Self { lines, total, width, descent: 0.0 }
    }

    fn above(name: &str, total: String, limit: f64, fonts: &Fonts) -> Self {
        // The total counts as the last word, whatever the spaces it holds.
        let word = total.replace(char::is_whitespace, ".");
        let mut lines = fonts.wrap(&format!("{name} {word}"), NAME, limit);
        if let Some(last) = lines.last_mut() {
            last.truncate(last.len() - word.len());
            last.truncate(last.trim_end().len());
        }
        let last = lines.last().map_or("", String::as_str);
        let descent = fonts.descent(last, NAME).max(fonts.descent(&total, TOTAL));
        let mut label = Self { lines, total, width: 0.0, descent };
        label.width = fonts.widest(&label.lines, NAME).max(label.last_width(fonts));
        label
    }

    /// The width of the line that ends with the total.
    pub fn last_width(&self, fonts: &Fonts) -> f64 {
        self.total_offset(fonts) + fonts.width(&self.total, TOTAL)
    }

    /// Where the total starts on the last line.
    pub fn total_offset(&self, fonts: &Fonts) -> f64 {
        let last = &self.lines[self.lines.len() - 1];
        if last.is_empty() { 0.0 } else { fonts.width(last, NAME) + TOTAL_GAP }
    }

    fn extra(&self) -> f64 {
        NAME_STEP * (self.lines.len() - 1) as f64
    }
}

pub struct Layout<'a> {
    pub network: &'a Network,
    /// The titles of the stages, when they have some.
    pub titles: Vec<Vec<String>>,
    /// One for each node.
    pub labels: Vec<Label>,
    /// What is written on each flow.
    pub values: Vec<String>,
    /// The top of each item, and its height.
    pub tops: Vec<f64>,
    pub heights: Vec<f64>,
    pub height: f64,
    /// The stage of each item.
    stages: Vec<usize>,
    /// The height of each flow.
    thicknesses: Vec<f64>,
    /// Where the flows start and end, from the top of their bars.
    ports: Vec<(f64, f64)>,
    gutter: f64,
    pitch: f64,
    /// How far the ribbons stay level on both sides of each stage.
    levels: Vec<f64>,
}

/// The ribbon of a flow, and whether a single curve goes past the stages it skips.
struct Route {
    ribbon: Ribbon,
    is_direct: bool,
}

impl<'a> Layout<'a> {
    /// A drawing at least as wide as `content`, between its margins.
    pub fn new(diagram: &Diagram, network: &'a Network, content: f64, fonts: &Fonts) -> Self {
        let scale = scale(network);
        let drawn = |quantity: Quantity| (scale * quantity.value()).max(super::THINNEST);
        let heights: Vec<f64> = network.quantities.iter().map(|&quantity| drawn(quantity)).collect();
        let mut stages = vec![0; heights.len()];
        for (stage, items) in network.stages.iter().enumerate() {
            items.iter().for_each(|&item| stages[item] = stage);
        }
        let last = network.stages.len() - 1;
        let is_outer = |node: NodeId| [0, last].contains(&stages[node]);
        let label = |(id, node): (NodeId, &crate::model::Node)| {
            let total = written(diagram, network.quantities[id]);
            if is_outer(id) {
                Label::beside(&node.title, total, fonts)
            } else {
                Label::above(&node.title, total, usual_or(INNER_LIMITS, network), fonts)
            }
        };
        let labels: Vec<Label> = diagram.nodes.iter().enumerate().map(label).collect();
        let extent = |(item, &height): (usize, &f64)| match labels.get(item) {
            None => Extent { height, ..Extent::default() },
            Some(label) if is_outer(item) => {
                let beyond = ((OUTER_TEXT + label.extra() - height) / 2.0).max(0.0);
                Extent { height, above: beyond, below: beyond, extra: 0.0 }
            }
            Some(label) => Extent { height, above: INNER_LINE + label.extra(), below: 0.0, extra: label.extra() },
        };
        let extents: Vec<Extent> = heights.iter().enumerate().map(extent).collect();
        let (tops, height) = stack(network, &extents, scale);
        let mut layout = Self {
            network,
            titles: diagram.groups.iter().map(|stage| fonts.wrap(&stage.title, GROUP_TITLE, HEADING_LIMIT)).collect(),
            labels,
            values: network.flows.iter().map(|flow| written(diagram, flow.quantity)).collect(),
            tops,
            heights,
            height,
            stages,
            thicknesses: network.flows.iter().map(|flow| drawn(flow.quantity)).collect(),
            ports: ports(network, scale),
            gutter: 0.0,
            pitch: 0.0,
            levels: vec![0.0; network.stages.len()],
        };
        layout.set_columns(content, fonts);
        layout
    }

    /// The width to give to a page of so many stages.
    pub fn usual_width(stages: usize) -> f64 {
        let known = WIDTHS.get(stages.saturating_sub(2)).copied();
        known.unwrap_or_else(|| WIDTHS[2] + STAGE_WIDTH * (stages - 4) as f64)
    }

    pub fn width(&self) -> f64 {
        2.0 * self.gutter + self.pitch * (self.network.stages.len() - 1) as f64
    }

    /// The abscissa of the middle of the bars of a stage.
    pub fn middle(&self, stage: usize) -> f64 {
        MARGIN + self.gutter + self.pitch * stage as f64
    }

    pub fn is_outer(&self, stage: usize) -> bool {
        stage == 0 || stage == self.network.stages.len() - 1
    }

    /// Spreads the stages, and keeps the ribbons level around those whose texts they would touch.
    fn set_columns(&mut self, content: f64, fonts: &Fonts) {
        let count = self.network.stages.len();
        let labels: Vec<f64> = (0..count).map(|stage| self.label_width(stage)).collect();
        let titles: Vec<f64> = (0..count)
            .map(|stage| self.titles.get(stage).map_or(0.0, |title| fonts.widest(title, GROUP_TITLE)))
            .collect();
        let gutter = |stage: usize| (labels[stage] + BAR / 2.0 + TEXT_GAP).max(titles[stage] / 2.0);
        // Up to the bars, which start on a multiple of 16.
        self.gutter = 16.0 * (NARROWEST_GUTTER.max(gutter(0)).max(gutter(count - 1)) / 16.0).ceil() + BAR / 2.0;
        for stage in (1..count - 1).filter(|&stage| labels[stage] > NARROW_LABEL) {
            self.levels[stage] = ceil8(labels[stage] / 2.0 - 64.0);
        }
        for flow in self.network.parts() {
            let stage = self.stages[self.network.flows[flow].way[0]];
            if let Some(level) = value::level(&self.values[flow], self.thicknesses[flow], fonts) {
                self.levels[stage] = self.levels[stage].max(ceil8(level));
            }
        }
        let reach = |stage: usize| if self.is_outer(stage) { BAR / 2.0 } else { labels[stage] / 2.0 };
        let reaches: Vec<f64> = (0..count).map(reach).collect();
        loop {
            let least = |stage: usize| {
                let curves = BAR + self.levels[stage] + self.levels[stage + 1] + usual_or(CURVES, self.network);
                let between_titles = f64::midpoint(titles[stage], titles[stage + 1]) + COLUMN_GAP;
                curves.max(between_titles).max(reaches[stage] + reaches[stage + 1] + COLUMN_GAP)
            };
            let wanted = NARROWEST_PITCH.max((content - 2.0 * self.gutter) / (count - 1) as f64);
            self.pitch = ceil8((0..count - 1).map(least).fold(wanted, f64::max));
            let ribbons: Vec<Ribbon> = self.routes().into_iter().map(|route| route.ribbon).collect();
            // As level as this, a ribbon goes under the whole text.
            let most = |stage: usize| labels[stage] / 2.0 + 8.0;
            let is_touched = |stage: &usize| {
                let texts = self.network.stages[*stage].iter().filter_map(|&item| self.text_above(item, *stage));
                let mut areas = texts.map(|text| text.inflate(CLEARANCE));
                self.levels[*stage] < most(*stage) && areas.any(|area| ribbons.iter().any(|r| r.touches(area)))
            };
            let touched: Vec<usize> = (1..count - 1).filter(is_touched).collect();
            if touched.is_empty() {
                return;
            }
            touched.into_iter().for_each(|stage| self.levels[stage] += LEVEL_STEP);
        }
    }

    /// The width of the widest text of a stage.
    fn label_width(&self, stage: usize) -> f64 {
        let labels = self.network.stages[stage].iter().filter_map(|&item| self.labels.get(item));
        labels.map(|label| label.width).fold(0.0, f64::max)
    }

    pub fn bar(&self, item: usize, stage: usize) -> Rect {
        Rect::new(self.middle(stage) - BAR / 2.0, self.tops[item], BAR, self.heights[item])
    }

    /// The text above a bar.
    fn text_above(&self, item: usize, stage: usize) -> Option<Rect> {
        let label = self.labels.get(item).filter(|_| !self.is_outer(stage))?;
        let baseline = self.tops[item] - RISE;
        let height = ASCENT + label.extra() + label.descent;
        let left = self.middle(stage) - label.width / 2.0;
        Some(Rect::new(left, baseline + label.descent - height, label.width, height))
    }

    /// What the bars and the texts above them take.
    pub fn taken(&self) -> Vec<Rect> {
        let own = |node: NodeId| {
            let stage = self.stages[node];
            [Some(self.bar(node, stage)), self.text_above(node, stage).map(|text| text.inflate(CLEARANCE))]
        };
        (0..self.network.node_count).flat_map(own).flatten().collect()
    }

    /// The ribbon of each flow. One that skips stages goes through the room left for it, or in a single curve when nothing
    /// is in its way.
    fn routes(&self) -> Vec<Route> {
        let mut routes: Vec<Route> = (0..self.network.flows.len())
            .map(|flow| Route { ribbon: Ribbon::new(self.runs(flow), self.thicknesses[flow]), is_direct: false })
            .collect();
        let mut skips: Vec<FlowId> = (0..routes.len()).filter(|&f| self.network.flows[f].way.len() > 2).collect();
        skips.sort_by_key(|&flow| std::cmp::Reverse(self.network.flows[flow].way.len()));
        for flow in skips {
            let runs = self.runs(flow);
            let direct = Ribbon::new([runs[0], runs[runs.len() - 1]], self.thicknesses[flow]);
            let overlap = |ribbon: &Ribbon| -> f64 {
                let others = routes.iter().enumerate().filter(|(other, _)| *other != flow);
                others.map(|(_, route)| ribbon.overlap(&route.ribbon)).sum()
            };
            let is_clear = overlap(&direct) < overlap(&routes[flow].ribbon) + NOTICED;
            if is_clear && self.is_free(flow, &direct, &routes) {
                routes[flow] = Route { ribbon: direct, is_direct: true };
            }
        }
        routes
    }

    fn runs(&self, flow: FlowId) -> Vec<Run> {
        let way = &self.network.flows[flow].way;
        let first = self.stages[way[0]];
        let last = way.len() - 1;
        let run = |(at, &item): (usize, &usize)| {
            let (middle, reach) = (self.middle(first + at), BAR / 2.0 + self.levels[first + at]);
            let top = self.tops[item];
            // The smallest flows are drawn higher than their share: the last one would go past the end of the bar.
            let port = |port: f64| top + port.min(self.heights[item] - self.thicknesses[flow]);
            match at {
                0 => Run { from: middle + BAR / 2.0, to: middle + reach, y: port(self.ports[flow].0) },
                _ if at == last => Run { from: middle - reach, to: middle - BAR / 2.0, y: port(self.ports[flow].1) },
                _ => Run { from: middle - reach, to: middle + reach, y: top },
            }
        };
        way.iter().enumerate().map(run).collect()
    }

    /// Whether a ribbon keeps its place in the stages it skips, away from their bars, their texts and the other ribbons.
    fn is_free(&self, flow: FlowId, ribbon: &Ribbon, routes: &[Route]) -> bool {
        let way = &self.network.flows[flow].way;
        let first = self.stages[way[0]];
        (1..way.len() - 1).all(|at| {
            let (stage, own) = (first + at, way[at]);
            let middle = self.middle(stage);
            let items = &self.network.stages[stage];
            let place = items.iter().position(|&item| item == own);
            items.iter().enumerate().filter(|(_, item)| **item != own).all(|(other, &item)| {
                let (top, bottom) = match self.network.flows.iter().position(|flow| flow.way[1..].contains(&item)) {
                    Some(passing) if !self.network.is_node(item) => {
                        (routes[passing].ribbon.top(middle), routes[passing].ribbon.bottom(middle))
                    }
                    _ => (self.tops[item], self.tops[item] + self.heights[item]),
                };
                let is_apart = if Some(other) < place {
                    bottom + PASSING <= ribbon.top(middle)
                } else {
                    ribbon.bottom(middle) + PASSING <= top
                };
                let text = self.text_above(item, stage).map(|text| text.inflate(PASSING_TEXT));
                is_apart && !text.is_some_and(|text| ribbon.touches(text))
            })
        })
    }

    /// The ribbon of each flow, and the lines that separate those that run side by side.
    pub fn ribbons(&self) -> (Vec<Ribbon>, Vec<(String, f64)>) {
        let routes = self.routes();
        let mut seams = Vec::new();
        for node in 0..self.network.node_count {
            let stage = self.stages[node];
            let level = self.levels[stage];
            for side in [Side::Left, Side::Right].into_iter().filter(|_| level > 0.0) {
                let way = if side == Side::Right { 1.0 } else { -1.0 };
                let face = self.middle(stage) + way * BAR / 2.0;
                let turn = face + way * level;
                for pair in self.network.face(node, side).windows(2) {
                    let [upper, lower] = [&routes[pair[0]], &routes[pair[1]]];
                    let width = (upper.ribbon.height.min(lower.ribbon.height) / 4.0).min(super::SEAM);
                    let is_crossed = |at: Point| {
                        let others = routes.iter().enumerate().filter(|(flow, _)| !pair.contains(flow));
                        let mut others = others.map(|(_, route)| &route.ribbon);
                        others.any(|ribbon| ribbon.touches(Rect::centered(at, width, width)))
                    };
                    let next = (stage as f64 + way) as usize;
                    let far = self.middle(next) - way * (BAR / 2.0 + self.levels[next]);
                    let (curved, tip) = seam(&upper.ribbon, &lower.ribbon, face, turn, far);
                    let is_level = upper.is_direct || lower.is_direct || is_crossed(tip);
                    seams.push((if is_level { level_seam(&lower.ribbon, face, turn) } else { curved }, width));
                }
            }
        }
        (routes.into_iter().map(|route| route.ribbon).collect(), seams)
    }
}
