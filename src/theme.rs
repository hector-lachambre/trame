//! Colour themes. A theme that makes a text hard to read is refused.

use std::path::Path;

use serde::Deserialize;

use crate::diagnostic::{Diagnostic, Result};

const LIGHT: &str = include_str!("../themes/light.toml");
const DARK: &str = include_str!("../themes/dark.toml");
/// WCAG AA for body text.
const MINIMAL_CONTRAST: f64 = 4.5;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub canvas: String,
    pub surface: String,
    pub shape: String,
    /// Fills of the groups, from the outermost to the innermost.
    pub groups: Vec<String>,
    pub frame: String,
    pub outline: String,
    pub ink: String,
    pub secondary: String,
    pub symbol: String,
    pub link: String,
    pub lifeline: String,
    pub accent: String,
    pub on_accent: String,
    pub on_accent_secondary: String,
    pub section_rule: String,
    /// What changes between two versions of an architecture, and the fill of its elements.
    pub added: String,
    pub added_fill: String,
    pub removed: String,
    pub changed: String,
    pub changed_fill: String,
    /// The outlines and the links that stay the same.
    pub unchanged: String,
}

impl Theme {
    /// Loads a built-in theme by name, or a theme file relative to `base`.
    pub fn load(name: &str, base: &Path) -> Result<Theme> {
        let source = match name {
            "light" => LIGHT.to_owned(),
            "dark" => DARK.to_owned(),
            path => std::fs::read_to_string(base.join(path)).map_err(|error| {
                Diagnostic::new(format!("cannot read the theme `{path}`: {error}"))
                    .help("use `light`, `dark`, or the path of a theme file")
            })?,
        };
        let is_not_valid =
            |error: toml::de::Error| Diagnostic::new(format!("the theme `{name}` is not valid: {}", error.message()));
        let theme: Theme = toml::from_str(&source).map_err(is_not_valid)?;
        for (key, value) in toml::from_str::<toml::Table>(&source).map_err(is_not_valid)? {
            let colors = value.as_array().map_or(std::slice::from_ref(&value), Vec::as_slice);
            if let Some(wrong) = colors.iter().find(|color| color.as_str().and_then(luminance).is_none()) {
                let message = format!("the theme `{name}` has a colour that is not `#RRGGBB`: `{key}` is {wrong}");
                return Err(Diagnostic::new(message));
            }
        }
        theme.validate(name)?;
        Ok(theme)
    }

    pub fn group(&self, depth: usize) -> &str {
        &self.groups[depth.min(self.groups.len() - 1)]
    }

    fn validate(&self, name: &str) -> Result<()> {
        if self.groups.is_empty() {
            return Err(Diagnostic::new(format!("the theme `{name}` has no group colour")));
        }
        let fills = [&self.canvas, &self.surface, &self.shape, &self.added_fill, &self.changed_fill];
        let backgrounds = fills.into_iter().chain(&self.groups);
        let mut pairs: Vec<(&str, &String, &String)> = Vec::new();
        for background in backgrounds {
            pairs.extend([("ink", &self.ink, background), ("secondary", &self.secondary, background)]);
        }
        pairs.extend(self.groups.iter().map(|group| ("symbol", &self.symbol, group)));
        pairs.extend([
            ("accent", &self.accent, &self.canvas),
            ("on_accent", &self.on_accent, &self.accent),
            ("added", &self.added, &self.canvas),
            ("removed", &self.removed, &self.canvas),
            ("changed", &self.changed, &self.canvas),
            ("on_accent_secondary", &self.on_accent_secondary, &self.accent),
        ]);
        for (role, text, background) in pairs {
            let contrast = contrast(text, background).expect("the colours are valid");
            if contrast < MINIMAL_CONTRAST {
                return Err(Diagnostic::new(format!(
                    "the theme `{name}` is hard to read: `{role}` ({text}) on {background} has a contrast of {contrast:.2}"
                ))
                .help(format!("texts need at least {MINIMAL_CONTRAST}")));
            }
        }
        Ok(())
    }
}

fn contrast(a: &str, b: &str) -> Option<f64> {
    let (a, b) = (luminance(a)?, luminance(b)?);
    Some((a.max(b) + 0.05) / (a.min(b) + 0.05))
}

/// Whether a colour can only be read on a dark background.
pub fn is_light(color: &str) -> bool {
    luminance(color).is_some_and(|luminance| luminance > 0.4)
}

fn luminance(color: &str) -> Option<f64> {
    let hex = color.strip_prefix('#').filter(|hex| hex.len() == 6 && hex.bytes().all(|c| c.is_ascii_hexdigit()))?;
    let channel = |at: usize| {
        let value = f64::from(u8::from_str_radix(&hex[at..at + 2], 16).ok()?) / 255.0;
        Some(if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) })
    };
    Some(0.2126 * channel(0)? + 0.7152 * channel(2)? + 0.0722 * channel(4)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_themes_are_readable() {
        for name in ["light", "dark"] {
            Theme::load(name, Path::new(".")).unwrap();
        }
    }

    #[test]
    fn the_deepest_groups_share_the_last_colour() {
        let theme = Theme::load("light", Path::new(".")).unwrap();
        let last = theme.groups.len() - 1;
        assert_eq!(theme.group(last), theme.groups[last]);
        assert_eq!(theme.group(last + 1), theme.groups[last]);
    }

    #[test]
    fn contrast_follows_wcag() {
        assert!((contrast("#000000", "#FFFFFF").unwrap() - 21.0).abs() < 1e-9);
        // The darkest colours follow a line, the others a curve.
        assert!((contrast("#0A0A0A", "#000000").unwrap() - 1.0607).abs() < 1e-4);
    }
}
