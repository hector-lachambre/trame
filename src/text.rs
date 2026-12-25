//! Text measurement with the embedded fonts, shaped the way a browser shapes it.

use rustybuzz::ttf_parser::Rect;
use rustybuzz::{Face, UnicodeBuffer};

use crate::diagnostic::{Diagnostic, Result};

pub const FONT_FAMILY: &str = "Inter";

/// A face of the font: its weight, upright or italic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    Regular,
    Medium,
    SemiBold,
    MediumItalic,
    SemiBoldItalic,
}

impl Weight {
    pub const ALL: [Weight; 5] =
        [Weight::Regular, Weight::Medium, Weight::SemiBold, Weight::MediumItalic, Weight::SemiBoldItalic];

    pub fn css(self) -> u16 {
        match self {
            Weight::Regular => 400,
            Weight::Medium | Weight::MediumItalic => 500,
            Weight::SemiBold | Weight::SemiBoldItalic => 600,
        }
    }

    pub fn is_italic(self) -> bool {
        matches!(self, Weight::MediumItalic | Weight::SemiBoldItalic)
    }

    pub fn ttf(self) -> &'static [u8] {
        match self {
            Weight::Regular => include_bytes!("../assets/fonts/Inter-Regular.ttf"),
            Weight::Medium => include_bytes!("../assets/fonts/Inter-Medium.ttf"),
            Weight::SemiBold => include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
            Weight::MediumItalic => include_bytes!("../assets/fonts/Inter-MediumItalic.ttf"),
            Weight::SemiBoldItalic => include_bytes!("../assets/fonts/Inter-SemiBoldItalic.ttf"),
        }
    }

    pub fn woff2(self) -> &'static [u8] {
        match self {
            Weight::Regular => include_bytes!("../assets/fonts/Inter-Regular.woff2"),
            Weight::Medium => include_bytes!("../assets/fonts/Inter-Medium.woff2"),
            Weight::SemiBold => include_bytes!("../assets/fonts/Inter-SemiBold.woff2"),
            Weight::MediumItalic => include_bytes!("../assets/fonts/Inter-MediumItalic.woff2"),
            Weight::SemiBoldItalic => include_bytes!("../assets/fonts/Inter-SemiBoldItalic.woff2"),
        }
    }
}

/// Size, weight and leading of a kind of text.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub size: f64,
    pub weight: Weight,
    pub line_height: f64,
}

pub const TITLE: Style = Style { size: 38.0, weight: Weight::SemiBold, line_height: 48.0 };
pub const SUBTITLE: Style = Style { size: 20.0, weight: Weight::Regular, line_height: 28.0 };
pub const GROUP_TITLE: Style = Style { size: 21.0, weight: Weight::SemiBold, line_height: 28.0 };
pub const NAME: Style = Style { size: 22.0, weight: Weight::SemiBold, line_height: 28.0 };
pub const DESCRIPTION: Style = Style { size: 18.0, weight: Weight::Regular, line_height: 24.0 };
pub const LABEL: Style = Style { size: 18.0, weight: Weight::Medium, line_height: 24.0 };

/// The descriptions of a graph. A page of 1200 pixels shrinks a large diagram, so they start from a larger size:
/// 18 up to 10 elements, 20 from 16 on.
pub fn description(crowding: f64) -> Style {
    Style { size: 18.0 + (4.0 * crowding).min(2.0).round(), ..DESCRIPTION }
}

/// The labels of a diagram that says a lot on its links, for the same reason.
pub fn label(crowding: f64) -> Style {
    Style { size: description(crowding).size, ..LABEL }
}

/// Height of a label, from the top of the capitals to the bottom of the descenders.
pub fn label_height(lines: usize) -> f64 {
    19.0 + LABEL.line_height * lines.saturating_sub(1) as f64
}

pub struct Fonts {
    faces: [Face<'static>; 5],
}

impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

impl Fonts {
    pub fn new() -> Self {
        Self {
            faces: Weight::ALL.map(|weight| Face::from_slice(weight.ttf(), 0).expect("the embedded fonts are valid")),
        }
    }

    pub fn width(&self, text: &str, style: Style) -> f64 {
        let face = &self.faces[style.weight as usize];
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        let advance: i32 = rustybuzz::shape(face, &[], buffer).glyph_positions().iter().map(|p| p.x_advance).sum();
        f64::from(advance) * style.size / f64::from(face.units_per_em())
    }

    /// How far the ink of a text goes under its baseline.
    pub fn descent(&self, text: &str, style: Style) -> f64 {
        self.farthest(text, style, |area| -area.y_min)
    }

    /// How far it goes over its baseline.
    pub fn ascent(&self, text: &str, style: Style) -> f64 {
        self.farthest(text, style, |area| area.y_max)
    }

    fn farthest(&self, text: &str, style: Style, side: impl Fn(Rect) -> i16) -> f64 {
        let face = &self.faces[style.weight as usize];
        let boxes = text.chars().filter_map(|c| face.glyph_bounding_box(face.glyph_index(c)?));
        let farthest = boxes.map(side).max().unwrap_or(0).max(0);
        f64::from(farthest) * style.size / f64::from(face.units_per_em())
    }

    pub fn widest(&self, lines: &[String], style: Style) -> f64 {
        lines.iter().map(|line| self.width(line, style)).fold(0.0, f64::max)
    }

    /// Breaks a text at its spaces: as few lines as possible, then lines as even as possible. A number stays with its unit
    /// when that takes no more lines.
    pub fn wrap(&self, text: &str, style: Style, limit: f64) -> Vec<String> {
        let words: Vec<String> = text
            .split(|c: char| c.is_whitespace() && c != '\u{a0}')
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect();
        let (whole, usual) =
            (self.even_lines(&with_units(&words), style, limit), self.even_lines(&words, style, limit));
        let fits = whole.len() <= usual.len() && self.widest(&whole, style) <= limit;
        if fits { whole } else { usual }
    }

    fn even_lines(&self, words: &[String], style: Style, limit: f64) -> Vec<String> {
        let greedy = |limit: f64| {
            let mut lines: Vec<String> = Vec::new();
            for word in words {
                match lines.last_mut() {
                    Some(line) if self.width(&format!("{line} {word}"), style) <= limit => {
                        line.push(' ');
                        line.push_str(word);
                    }
                    _ => lines.push(word.clone()),
                }
            }
            lines
        };
        let lines = greedy(limit);
        if lines.len() <= 1 {
            return lines;
        }
        // The narrowest limit that keeps the same number of lines gives the most even ones.
        let (mut low, mut high) = (0.0, limit);
        for _ in 0..12 {
            let middle = f64::midpoint(low, high);
            if greedy(middle).len() > lines.len() { low = middle } else { high = middle }
        }
        greedy(high)
    }

    /// Refuses a text the embedded fonts cannot draw, rather than leaving it to a fallback font.
    pub fn check(&self, text: &str) -> Result<()> {
        match text.chars().find(|&c| self.faces[0].glyph_index(c).is_none()) {
            None => Ok(()),
            Some(missing) => Err(Diagnostic::new(format!("the embedded font has no `{missing}` ({text:?})"))
                .help("Latin letters, punctuation, arrows and common signs are available")),
        }
    }
}

/// Joins each number to the word that follows it: `30 days`.
fn with_units(words: &[String]) -> Vec<String> {
    let is_number = |word: &str| word.chars().all(|c| c.is_ascii_digit() || ".,".contains(c));
    let mut joined: Vec<String> = Vec::new();
    for word in words {
        let is_unit = word.starts_with(char::is_lowercase);
        match joined.last_mut() {
            Some(last) if is_unit && is_number(last) => {
                last.push(' ');
                last.push_str(word);
            }
            _ => joined.push(word.clone()),
        }
    }
    joined
}

/// Share of its width that a label can keep once it is broken in two.
const NARROWED: f64 = 0.7;

/// Breaks a label longer than `limit`, rather before its guard or its action than in the middle of a sentence.
pub fn label_lines(label: &str, limit: Option<f64>, fonts: &Fonts) -> Vec<String> {
    match limit {
        Some(limit) if fonts.width(label, LABEL) > limit => broken(label, limit, fonts),
        _ => vec![label.to_owned()],
    }
}

/// The same label on one more line, for a narrow place beside an upright link.
pub fn narrow_label(label: &str, limit: Option<f64>, fonts: &Fonts) -> Option<Vec<String>> {
    let width = fonts.width(label, LABEL);
    let lines = broken(label, NARROWED * width, fonts);
    (limit.is_some_and(|limit| width <= limit) && lines.len() == 2).then_some(lines)
}

/// Lines of at most `limit`, unless a single word is longer.
fn broken(label: &str, limit: f64, fonts: &Fonts) -> Vec<String> {
    let mut breaks: Vec<usize> = [" [", " / "].iter().flat_map(|mark| label.match_indices(mark)).map(|m| m.0).collect();
    breaks.extend([0, label.len()]);
    breaks.sort_unstable();
    let mut lines: Vec<String> = Vec::new();
    for part in breaks.windows(2).flat_map(|ends| fonts.wrap(&label[ends[0]..ends[1]], LABEL, limit)) {
        match lines.last_mut() {
            Some(line) if fonts.width(&format!("{line} {part}"), LABEL) <= limit => {
                line.push(' ');
                line.push_str(&part);
            }
            _ => lines.push(part),
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_stays_with_its_unit() {
        let fonts = Fonts::new();
        let lines = |limit: f64| fonts.wrap("session, 30 days instead of 1", LABEL, limit);
        assert_eq!(lines(190.0), ["session, 30 days", "instead of 1"]);
        // Unless it takes one more line.
        assert!(lines(60.0).iter().all(|line| fonts.width(line, LABEL) <= 80.0));
    }

    #[test]
    fn wrapping_balances_the_lines() {
        let lines = Fonts::new().wrap("a new candidate on every single fix", DESCRIPTION, 240.0);
        assert_eq!(lines, ["a new candidate", "on every single fix"]);
    }

    #[test]
    fn unknown_glyphs_are_refused() {
        let fonts = Fonts::new();
        assert!(fonts.check("Café → 100 %").is_ok());
        assert!(fonts.check("漢字").is_err());
    }
}
