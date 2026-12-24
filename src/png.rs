//! PNG output, drawn with the embedded fonts only so that every machine gives the same pixels.

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{FontdbResolver, Options, Resolvers, Tree, fontdb::Database};

use crate::diagnostic::{Diagnostic, Result};
use crate::text::Weight;

/// Longest side of a picture. Viewers refuse larger ones, and the memory would not always hold them.
const LONGEST_SIDE: u32 = 32_768;

pub fn to_png(svg: &str, scale: f32) -> Result<Vec<u8>> {
    let fonts = FontdbResolver::new(|| {
        let mut fonts = Database::new();
        for weight in Weight::ALL {
            fonts.load_font_data(weight.ttf().to_vec());
        }
        fonts
    });
    let resolvers = Resolvers { font: &fonts, ..Resolvers::default() };
    let tree = Tree::from_str(svg, &Options::default(), &resolvers)
        .map_err(|error| Diagnostic::new(format!("cannot read the SVG: {error}")))?;
    let size = tree.size().to_int_size().scale_by(scale);
    let mut pixmap = size
        .filter(|size| size.width().max(size.height()) <= LONGEST_SIDE)
        .and_then(|size| Pixmap::new(size.width(), size.height()))
        .ok_or_else(|| {
            Diagnostic::new(format!("a PNG cannot be drawn at the scale {scale}"))
                .help(format!("its sides go from 1 to {LONGEST_SIDE} pixels"))
        })?;
    resvg::render(&tree, Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|error| Diagnostic::new(format!("cannot write the PNG: {error}")))
}
