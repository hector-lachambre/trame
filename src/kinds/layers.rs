//! Layers: what a system stands on. Each layer uses the one under it, and a few stand beside all the others.
//!
//! The layers are a single block. The lower edge of each one dips into the next one under its name or its number, which
//! says what it stands on.

mod language;
mod rows;

use super::Kind;
use crate::delta;
use crate::diagnostic::{Diagnostic, Result};
use crate::geometry::{Point, Rect, Size};
use crate::graph::{Numbered, Traits};
use crate::model::{Change, Diagram, Group, Node};
use crate::shapes::{Paint, ceil8};
use crate::svg::{Anchor, Canvas, MARGIN, num};
use crate::text::{Fonts, NAME, Style, TITLE};
use crate::theme::Theme;
use language::GRAMMAR;
use rows::{COMPONENT, Look, Row, Text, Widths};

pub static KIND: Kind = Kind {
    name: "layers",
    page: include_str!("../../docs/kinds/layers.md"),
    grammar: GRAMMAR,
    traits: Traits { numbered: Numbered::Groups, ..Traits::STANDARD },
    render: Some(render),
    warnings,
};

const LAYER: Look = Look {
    name: NAME,
    baseline: 22.0,
    description: 27.0,
    sign: delta::TITLE_SIGN,
    sign_room: delta::title_offset,
    has_margin: false,
};
/// The names aligned on the left stay so when only some of them have a sign.
const ALIGNED_LAYER: Look = Look { has_margin: true, ..LAYER };
const NUMBER: Style = TITLE;

/// Width of the block for a few layers, for more of them, and the widest one before a word asks for more.
const FEW: f64 = 624.0;
const USUAL: f64 = 1104.0;
const WIDEST: f64 = 1504.0;
/// How many layers take the usual width.
const SEVERAL: usize = 4;
const RADIUS: f64 = 24.0;
const RULE: f64 = 1.5;

/// The column of the names: its narrowest width, its widest text, and the space beside a centred name.
const HEADER: f64 = 208.0;
const HEADER_TEXT: f64 = 360.0;
const INSET: f64 = 32.0;
/// Space beside a text aligned on the left.
const EDGE: f64 = 24.0;
/// The column of the numbers, and the space it keeps around them.
const NUMBERS: f64 = 88.0;
const NUMBER_INSETS: f64 = 48.0;
/// Widest text of a layer without components.
const ALONE_TEXT: f64 = 480.0;
/// Narrowest layer that stands beside the others, and its widest text.
const CROSSING: f64 = 224.0;
const CROSSING_TEXT: f64 = 240.0;

/// Lowest layer, without icons then with some.
const LOWEST: f64 = 96.0;
const LOWEST_WITH_ICONS: f64 = 128.0;
/// Space above and under the text of a layer together, under its components, and for one without any.
const TEXT_AIR: f64 = 40.0;
const ROWS_AIR: f64 = 56.0;
const ALONE_AIR: f64 = 48.0;
/// The same around the title of a crossing layer, then around each of its components.
const TITLE_AIR: f64 = 64.0;
const SLOT_AIR: f64 = 32.0;
/// Above the first component of a crossing layer, and under the last one.
const SLOTS_INSET: f64 = 8.0;
/// How far a name moves away from the dip above it, and a number, which is taller.
const NAME_SHIFT: f64 = 4.0;
const NUMBER_SHIFT: f64 = 3.0;

/// The narrowest and the most comfortable widths of a column.
#[derive(Debug, Clone, Copy, Default)]
struct Room {
    least: f64,
    wished: f64,
}

impl Room {
    fn plus(self, other: Room) -> Room {
        Room { least: self.least + other.least, wished: self.wished + other.wished }
    }

    fn max(self, other: Room) -> Room {
        Room { least: self.least.max(other.least), wished: self.wished.max(other.wished) }
    }

    /// Room for a text of at most `limit` between `insets`, unless a word is longer.
    fn around(text: Widths, insets: f64, narrowest: f64, limit: f64) -> Room {
        let width = |text: f64| ceil8(narrowest.max(insets + text));
        Room { least: width(text.word), wished: width(text.word.max(text.line.min(limit))) }
    }
}

/// A layer and what it holds.
struct Part<'a> {
    group: &'a Group,
    components: Vec<&'a Node>,
}

impl<'a> Part<'a> {
    fn is_crossing(&self) -> bool {
        self.group.frame.is_some()
    }

    /// An icon alone among names would draw the eye for no reason.
    fn has_icons(&self) -> bool {
        !self.components.is_empty() && self.components.iter().all(|component| component.icon.is_some())
    }

    fn text(&self, look: &'static Look, limit: f64, fonts: &Fonts) -> Text {
        let Group { title, description, change, .. } = self.group;
        Text::new(title, description.as_deref(), *change, look, limit, fonts)
    }

    fn text_widths(&self, look: &Look, fonts: &Fonts) -> Widths {
        let Group { title, description, change, .. } = self.group;
        Widths::of(title, description.as_deref(), *change, look, fonts)
    }

    fn component_widths(&self, fonts: &Fonts) -> Widths {
        let widths =
            |node: &&Node| Widths::of(&node.title, node.description.as_deref(), node.change, &COMPONENT, fonts);
        self.components.iter().map(widths).fold(Widths::default(), Widths::max)
    }

    /// The room of its components, beside its name.
    fn field(&self, fonts: &Fonts) -> Room {
        let widths = self.component_widths(fonts);
        let column = Room::around(widths, rows::INSETS, rows::NARROWEST, rows::TEXT_LIMIT);
        let columns = self.components.len().min(rows::MOST) as f64;
        Room { least: column.least, wished: columns * column.wished }
    }

    /// The accent stops at the name, so that the components keep their colours.
    fn is_highlighted_by_its_name(&self) -> bool {
        self.group.highlighted && !self.components.is_empty()
    }

    /// The room of a layer that stands beside the others.
    fn track(&self, fonts: &Fonts) -> Room {
        let widths = self.text_widths(&LAYER, fonts).max(self.component_widths(fonts));
        Room::around(widths, 2.0 * INSET, CROSSING, CROSSING_TEXT)
    }

    /// The width that a layer without components leaves to its number.
    fn numbers(&self, columns: &Columns) -> f64 {
        if self.group.number.is_some() { columns.numbers } else { 0.0 }
    }

    fn rows(&self, width: f64, fonts: &Fonts) -> Vec<Row<'a>> {
        rows::arrange(&self.components, width, self.has_icons(), fonts)
    }

    /// The colours of its text and of its fill, which is `usual` for a layer that stays the same.
    fn paint<'t>(&self, usual: &'t str, theme: &'t Theme) -> Paint<'t> {
        if self.group.highlighted {
            return Paint::highlighted(theme);
        }
        let fill = match self.group.change {
            Some(Change::Added) => &theme.added_fill,
            Some(Change::Removed) => &theme.surface,
            Some(Change::Changed) => &theme.changed_fill,
            None => usual,
        };
        Paint {
            fill,
            line: &theme.frame,
            seam: &theme.frame,
            name: &theme.ink,
            description: &theme.secondary,
            symbol: &theme.symbol,
            width: RULE,
        }
    }
}

/// The widths that the layers share.
struct Columns {
    /// The column of the numbers, 0 without any.
    numbers: f64,
    /// Space on both sides of the names.
    insets: (f64, f64),
    /// How the names beside components are written.
    look: &'static Look,
    header: Room,
    field: Room,
    alone: Room,
}

impl Columns {
    fn new(layers: &[Part], fonts: &Fonts) -> Self {
        let digits = layers.iter().filter_map(|layer| Some(fonts.width(&layer.group.number?.to_string(), NUMBER)));
        let widest = digits.reduce(f64::max);
        let numbers = widest.map_or(0.0, |width| ceil8(NUMBERS.max(width + NUMBER_INSETS)));
        let (alone, filled): (Vec<_>, Vec<_>) = layers.iter().partition(|layer| layer.components.is_empty());
        let is_aligned = numbers > 0.0 || filled.iter().any(|layer| layer.group.description.is_some());
        let (insets, look) = if is_aligned {
            let signs = filled.iter().map(|layer| delta::title_offset(layer.group.change)).fold(0.0, f64::max);
            let start = if numbers > 0.0 { numbers } else { EDGE };
            ((start + signs, EDGE), &ALIGNED_LAYER)
        } else {
            ((INSET, INSET), &LAYER)
        };
        let names = filled.iter().map(|layer| layer.text_widths(look, fonts)).reduce(Widths::max);
        let header = |names| Room::around(names, insets.0 + insets.1, HEADER, HEADER_TEXT);
        let alone = alone
            .iter()
            .map(|layer| Room::around(layer.text_widths(&LAYER, fonts), numbers + 2.0 * INSET, 0.0, ALONE_TEXT));
        Self {
            numbers,
            insets,
            look,
            header: names.map(header).unwrap_or_default(),
            field: filled.iter().map(|layer| layer.field(fonts)).fold(Room::default(), Room::max),
            alone: alone.fold(Room::default(), Room::max),
        }
    }

    fn room(&self) -> Room {
        self.header.plus(self.field).max(self.alone)
    }
}

/// A layer in its place.
struct Layer<'a> {
    part: Part<'a>,
    area: Rect,
    text: Text,
    rows: Vec<Row<'a>>,
}

/// A layer that stands beside the others.
struct Crossing<'a> {
    part: Part<'a>,
    area: Rect,
    text: Text,
    /// Height of its title, when it holds components.
    title: f64,
    /// Its components, each with the middle of its place.
    slots: Vec<(Row<'a>, f64)>,
}

struct Stack<'a> {
    area: Rect,
    columns: Columns,
    /// Width of the column of the names.
    header: f64,
    layers: Vec<Layer<'a>>,
    crossings: Vec<Crossing<'a>>,
}

fn render(diagram: &Diagram, theme: &Theme, fonts: &Fonts) -> Result<String> {
    let held = |id: usize| diagram.nodes.iter().filter(move |node| node.parent == Some(id)).collect();
    let parts = diagram.groups.iter().enumerate().map(|(id, group)| Part { group, components: held(id) });
    let (crossings, layers): (Vec<Part>, Vec<Part>) = parts.partition(Part::is_crossing);
    let columns = Columns::new(&layers, fonts);
    let tracks: Vec<Room> = crossings.iter().map(|crossing| crossing.track(fonts)).collect();
    let room = tracks.iter().copied().fold(columns.room(), Room::plus);
    let usual = if layers.len() < SEVERAL && crossings.is_empty() { FEW } else { USUAL };

    let mut canvas = Canvas::new(theme, fonts);
    let (width, top) = canvas.header(diagram, usual.max(room.least).max(room.wished.min(WIDEST)));
    let origin = Point::new(MARGIN, top);
    // The layers beside the others grow from their narrowest width as far as the page allows.
    let surplus = width - 2.0 * MARGIN - room.least;
    let growth: f64 = tracks.iter().map(|track| track.wished - track.least).sum();
    let share = if growth > surplus { surplus / growth } else { 1.0 };
    let tracks: Vec<f64> =
        tracks.iter().map(|track| (track.least + share * (track.wished - track.least)).floor()).collect();
    let stack = Stack::new(origin, width - 2.0 * MARGIN, columns, layers, crossings, &tracks, fonts);
    stack.draw(&mut canvas, diagram.delta);
    Ok(canvas.finish(diagram, Size { width, height: stack.area.bottom() + MARGIN }))
}

impl<'a> Stack<'a> {
    fn new(
        origin: Point,
        width: f64,
        columns: Columns,
        layers: Vec<Part<'a>>,
        crossings: Vec<Part<'a>>,
        tracks: &[f64],
        fonts: &Fonts,
    ) -> Self {
        let main = width - tracks.iter().sum::<f64>();
        let header = columns.header.wished.min(main - columns.field.least);
        let mut x = origin.x + main;
        let mut crossings: Vec<Crossing> = crossings
            .into_iter()
            .zip(tracks)
            .map(|(part, &track)| {
                let area = Rect::new(x, origin.y, track, 0.0);
                x += track;
                Crossing::new(part, area, fonts)
            })
            .collect();
        let lowest = if layers.iter().any(Part::has_icons) { LOWEST_WITH_ICONS } else { LOWEST };
        let mut layers: Vec<Layer> = layers
            .into_iter()
            .map(|part| {
                let is_alone = part.components.is_empty();
                let text = if is_alone {
                    part.text(&LAYER, main - part.numbers(&columns) - 2.0 * INSET, fonts)
                } else {
                    part.text(columns.look, header - columns.insets.0 - columns.insets.1, fonts)
                };
                let rows = part.rows(main - header, fonts);
                let height = match is_alone {
                    true => LOWEST.max(text.height() + ALONE_AIR),
                    false => lowest.max(text.height() + TEXT_AIR).max(rows::height(&rows) + ROWS_AIR),
                };
                Layer { part, area: Rect::new(origin.x, 0.0, main, ceil8(height)), text, rows }
            })
            .collect();

        // The lowest layers grow until everything beside them fits.
        let heights: Vec<f64> = layers.iter().map(|layer| layer.area.height).collect();
        let beside = crossings.iter().map(Crossing::height).fold(0.0, f64::max);
        let level = ceil8(level(&heights, beside));
        let mut y = origin.y;
        for layer in &mut layers {
            layer.area = Rect { y, height: layer.area.height.max(level), ..layer.area };
            y = layer.area.bottom();
        }
        crossings.iter_mut().for_each(|crossing| crossing.stretch(y - origin.y));
        Self { area: Rect::new(origin.x, origin.y, width, y - origin.y), columns, header, layers, crossings }
    }

    fn draw(&self, canvas: &mut Canvas, is_delta: bool) {
        let theme = canvas.theme;
        self.fill(canvas, self.area, None, &theme.surface);
        for Crossing { part, area, title, .. } in &self.crossings {
            let paint = part.paint(theme.group(0), theme);
            if part.is_highlighted_by_its_name() {
                self.fill(canvas, *area, None, theme.group(0));
                self.fill(canvas, Rect { height: *title, ..*area }, None, paint.fill);
            } else {
                self.fill(canvas, *area, None, paint.fill);
            }
        }
        // From the lowest one, so that each edge covers the layer under it.
        for (index, layer) in self.layers.iter().enumerate().rev() {
            if layer.part.is_highlighted_by_its_name() {
                self.fill(canvas, layer.area, None, theme.group(0));
            }
            let width = if layer.rows.is_empty() { layer.area.width } else { self.header };
            let dip = (index + 1 < self.layers.len()).then(|| self.dip(layer));
            let paint = layer.part.paint(self.tint(index, theme), theme);
            self.fill(canvas, Rect { width, ..layer.area }, dip, paint.fill);
        }
        self.draw_rules(canvas);
        let above = std::iter::once(None).chain(self.layers.iter().map(Some));
        for (layer, above) in self.layers.iter().zip(above) {
            self.draw_layer(canvas, layer, above, is_delta);
        }
        self.crossings.iter().for_each(|crossing| crossing.draw(canvas, is_delta));
    }

    /// The deeper a layer, the darker its name stands.
    fn tint<'t>(&self, index: usize, theme: &'t Theme) -> &'t str {
        theme.group(theme.groups.len() * index / self.layers.len())
    }

    /// Fills a part of the block, whose outer corners are round.
    fn fill(&self, canvas: &mut Canvas, part: Rect, dip: Option<Dip>, color: &str) {
        let is_left = part.x == self.area.x;
        let is_right = part.right() == self.area.right();
        let (is_top, is_bottom) = (part.y == self.area.y, part.bottom() == self.area.bottom());
        let radius = |is_outer: bool| if is_outer { RADIUS } else { 0.0 };
        let [top_left, top_right] = [is_left, is_right].map(|side| radius(side && is_top));
        let [bottom_left, bottom_right] = [is_left, is_right].map(|side| radius(side && is_bottom));
        let edge = dip.map(|dip| dip.reversed()).unwrap_or_default();
        let data = format!(
            "M{} {}H{}{}V{}{}{edge}H{}{}V{}{}Z",
            num(part.x + top_left),
            num(part.y),
            num(part.right() - top_right),
            corner(top_right, 1.0, 1.0),
            num(part.bottom() - bottom_right),
            corner(bottom_right, -1.0, 1.0),
            num(part.x + bottom_left),
            corner(bottom_left, -1.0, -1.0),
            num(part.y + top_left),
            corner(top_left, 1.0, -1.0),
        );
        canvas.path(&data, color, None);
    }

    /// Where the lower edge of a layer goes down, under its number or its name.
    fn dip(&self, layer: &Layer) -> Dip {
        let (width, shape) = match (self.columns.numbers > 0.0, layer.rows.is_empty()) {
            (true, _) => (self.columns.numbers, NARROW_DIP),
            (false, true) => (layer.area.width, NARROW_DIP),
            (false, false) => (self.header, WIDE_DIP),
        };
        Dip { center: Point::new(layer.area.x + width / 2.0, layer.area.bottom()), shape }
    }

    /// The lines between the layers. A change of fill is enough around what is in the accent.
    fn draw_rules(&self, canvas: &mut Canvas) {
        let theme = canvas.theme;
        let is_highlighted = |part: &Part| part.group.highlighted;
        let is_accent = |part: &Part| part.group.highlighted && part.components.is_empty();
        let mut rules = String::new();
        for pair in self.layers.windows(2) {
            let area = pair[0].area;
            if !pair.iter().any(|layer| is_highlighted(&layer.part)) {
                let dip = self.dip(&pair[0]);
                rules += &format!("M{} {}{}H{}", num(area.x), num(area.bottom()), dip.data(), num(area.right()));
            } else if !pair.iter().any(|layer| is_accent(&layer.part)) {
                rules += &format!("M{} {}H{}", num(area.x + self.header), num(area.bottom()), num(area.right()));
            }
        }
        for Layer { part, area, rows, .. } in &self.layers {
            if !rows.is_empty() && !is_highlighted(part) {
                rules += &format!("M{} {}V{}", num(area.x + self.header), num(area.y), num(area.bottom()));
            }
            if !is_accent(part) && self.crossings.first().is_some_and(|crossing| !is_accent(&crossing.part)) {
                rules += &format!("M{} {}V{}", num(area.right()), num(area.y), num(area.bottom()));
            }
        }
        for pair in self.crossings.windows(2) {
            if !pair.iter().any(|crossing| is_accent(&crossing.part)) {
                let area = pair[1].area;
                rules += &format!("M{} {}V{}", num(area.x), num(area.y), num(area.bottom()));
            }
        }
        if !rules.is_empty() {
            canvas.path(&rules, "none", Some((&theme.frame, RULE)));
        }
        canvas.rect(self.area, RADIUS, "none", Some((&theme.frame, RULE)));
    }

    fn draw_layer(&self, canvas: &mut Canvas, layer: &Layer, above: Option<&Layer>, is_delta: bool) {
        let theme = canvas.theme;
        let Layer { part, area, text, rows } = layer;
        let paint = part.paint(theme.group(0), theme);
        let Columns { numbers, insets, look, .. } = self.columns;
        let middle = area.center().y;
        if let Some(number) = part.group.number {
            let shift = if above.is_some() { NUMBER_SHIFT } else { 0.0 };
            let at = Point::new(area.x + numbers / 2.0, middle + 14.0 + shift);
            canvas.text(&number.to_string(), at, NUMBER, paint.symbol, Anchor::Middle);
        }
        let is_under_a_dip = numbers == 0.0 && above.is_some_and(|above| above.rows.is_empty() == rows.is_empty());
        let middle = if is_under_a_dip { middle + NAME_SHIFT } else { middle };
        let (x, anchor) = match (rows.is_empty(), look.has_margin) {
            (true, _) => (area.x + f64::midpoint(part.numbers(&self.columns), area.width), Anchor::Middle),
            (false, true) => (area.x + insets.0, Anchor::Start),
            (false, false) => (area.x + self.header / 2.0, Anchor::Middle),
        };
        text.draw_centered(canvas, Point::new(x, middle), anchor, &paint);
        let colors = |node: &Node| colors(node, is_delta, theme);
        rows::draw(canvas, rows, Point::new(area.x + self.header, area.center().y), &theme.frame, colors);
    }
}

impl<'a> Crossing<'a> {
    fn new(part: Part<'a>, area: Rect, fonts: &Fonts) -> Self {
        let text = part.text(&LAYER, area.width - 2.0 * INSET, fonts);
        let title = if part.components.is_empty() { 0.0 } else { ceil8(LOWEST.max(text.height() + TITLE_AIR)) };
        let has_icons = part.has_icons();
        let row = |node: &&'a Node| Row::alone(node, area.width, has_icons, fonts);
        let slots = part.components.iter().map(|node| (row(node), 0.0)).collect();
        Self { part, area, text, title, slots }
    }

    fn slot_heights(&self) -> Vec<f64> {
        self.slots.iter().map(|(row, _)| ceil8(row.height + SLOT_AIR)).collect()
    }

    fn height(&self) -> f64 {
        if self.slots.is_empty() {
            return ceil8(LOWEST.max(self.text.height() + ALONE_AIR));
        }
        self.title + 2.0 * SLOTS_INSET + self.slot_heights().iter().sum::<f64>()
    }

    /// Shares the height of the layers between the components.
    fn stretch(&mut self, height: f64) {
        self.area.height = height;
        let heights = self.slot_heights();
        let level = level(&heights, height - self.title - 2.0 * SLOTS_INSET);
        let mut y = self.area.y + self.title + SLOTS_INSET;
        for ((_, middle), height) in self.slots.iter_mut().zip(heights) {
            let height = height.max(level);
            *middle = y + height / 2.0;
            y += height;
        }
    }

    fn draw(&self, canvas: &mut Canvas, is_delta: bool) {
        let theme = canvas.theme;
        let Self { part, area, title, .. } = self;
        let paint = part.paint(theme.group(0), theme);
        let middle = if self.slots.is_empty() { area.center().y } else { area.y + title / 2.0 + SLOTS_INSET };
        let at = Point::new(area.center().x, middle);
        self.text.draw_centered(canvas, at, Anchor::Middle, &paint);
        if !self.slots.is_empty() && !part.group.highlighted {
            let rule = format!("M{} {}H{}", num(area.x + INSET), num(area.y + title), num(area.right() - INSET));
            canvas.path(&rule, "none", Some((&theme.frame, RULE)));
        }
        for (row, middle) in &self.slots {
            row.draw(canvas, Point::new(area.x, *middle), &theme.frame, |node| colors(node, is_delta, theme));
        }
    }
}

fn colors<'t>(node: &Node, is_delta: bool, theme: &'t Theme) -> Paint<'t> {
    if is_delta { delta::paint(node, theme) } else { Paint::of(node, theme) }
}

/// The lower edge of a layer, where it goes down into the next one.
struct Dip {
    center: Point,
    /// Half of its width, the two handles of its curve, and its depth.
    shape: [f64; 4],
}

const WIDE_DIP: [f64; 4] = [42.0, 24.0, 14.0, 14.0];
const NARROW_DIP: [f64; 4] = [32.0, 18.0, 10.0, 12.0];

impl Dip {
    /// The path from the left to the right.
    fn data(&self) -> String {
        self.path(1.0)
    }

    fn reversed(&self) -> String {
        self.path(-1.0)
    }

    fn path(&self, direction: f64) -> String {
        let Point { x, y } = self.center;
        let [half, outer, inner, depth] = self.shape;
        let at = |offset: f64| num(x + direction * offset);
        let (y, bottom) = (num(y), num(y + depth));
        format!(
            "H{}C{} {y} {} {bottom} {} {bottom}S{} {y} {} {y}",
            at(-half),
            at(-outer),
            at(-inner),
            num(x),
            at(outer),
            at(half)
        )
    }
}

/// A quarter of a circle that turns clockwise, from the end of one side to the start of the next one.
fn corner(radius: f64, x: f64, y: f64) -> String {
    let r = num(radius);
    if radius == 0.0 { String::new() } else { format!("a{r} {r} 0 0 1 {} {}", num(radius * x), num(radius * y)) }
}

/// The height that the lowest ones have to reach for all of them to take `total`.
fn level(heights: &[f64], total: f64) -> f64 {
    let mut sorted = heights.to_vec();
    sorted.sort_by(f64::total_cmp);
    let reached = |count: usize| (total - sorted[count..].iter().sum::<f64>()) / count as f64;
    let count = (1..sorted.len()).find(|&count| reached(count) <= sorted[count]).unwrap_or(sorted.len());
    if count == 0 { 0.0 } else { reached(count) }
}

/// The icons of a layer where some components have none.
fn warnings(diagram: &Diagram) -> Vec<Diagnostic> {
    let has_icons = |node: &Node| diagram.nodes.iter().any(|other| other.parent == node.parent && other.icon.is_some());
    let bare = diagram.nodes.iter().filter(|node| node.icon.is_none() && has_icons(node));
    let warning = |node: &Node| {
        Diagnostic::at(node.span, format!("`{}` has no icon, so those of its layer are not drawn", node.name))
            .warning()
            .help("give one to each component of the layer, or to none")
    };
    bare.map(warning).collect()
}
