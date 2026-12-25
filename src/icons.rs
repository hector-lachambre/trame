//! The icons: a built-in set drawn with a single stroke, and the official set of AWS.

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        const LINE_ICONS: &[(&str, &str)] = &[$(($name, include_str!(concat!("../assets/icons/", $name, ".svg")))),*];
    };
}

icons![
    "activity",
    "bell",
    "browser",
    "bucket",
    "calendar",
    "card",
    "chart",
    "chat",
    "check",
    "clock",
    "cloud",
    "cluster",
    "code",
    "dashboard",
    "external",
    "file",
    "folder",
    "font",
    "function",
    "gateway",
    "globe",
    "home",
    "image",
    "key",
    "laptop",
    "location",
    "lock",
    "mail",
    "mesh",
    "mobile",
    "model",
    "network",
    "package",
    "people",
    "person",
    "pipeline",
    "processor",
    "queue",
    "repo",
    "search",
    "server",
    "service",
    "shield",
    "shop",
    "store",
    "trace",
    "truck",
    "warning",
];

/// One `<symbol>` per line, sorted by name. See `assets/aws/import.py`.
const AWS_ICONS: &str = include_str!("../assets/aws/icons.svg");
/// The full name of a service, then its short one, which its icon has.
const AWS_SHORT_NAMES: &str = include_str!("../assets/aws/short-names.txt");
const AWS_PREFIX: &str = "aws/";
const AWS_GROUP_PREFIX: &str = "group-";
/// Ends the name of the version that AWS draws for dark backgrounds.
const AWS_DARK_SUFFIX: &str = "@dark";

pub enum Icon {
    /// Strokes on a 24 by 24 grid, painted in the colour of the text around them.
    Line(&'static str),
    /// Shapes with their own colours, on a square grid of this size.
    Colored { shapes: &'static str, size: f64 },
}

pub fn find(name: &str) -> Option<Icon> {
    match name.strip_prefix(AWS_PREFIX) {
        Some(name) => aws(name),
        None => {
            let (_, svg) = LINE_ICONS.iter().find(|(icon, _)| *icon == name)?;
            Some(Icon::Line(inner(svg, "</svg>")?))
        }
    }
}

/// The icon, in the version made for a dark background when there is one.
pub fn find_on_dark(name: &str) -> Option<Icon> {
    name.strip_prefix(AWS_PREFIX).and_then(|name| aws(&format!("{name}{AWS_DARK_SUFFIX}"))).or_else(|| find(name))
}

pub fn line_names() -> impl Iterator<Item = &'static str> {
    LINE_ICONS.iter().map(|(name, _)| *name)
}

/// The icons an element can take, without `aws/`. Those of the groups belong to their frame.
pub fn aws_names() -> impl Iterator<Item = &'static str> {
    AWS_ICONS
        .lines()
        .filter_map(|line| line.strip_prefix("<symbol id=\"")?.split('"').next())
        .filter(|name| !name.starts_with(AWS_GROUP_PREFIX) && !name.ends_with(AWS_DARK_SUFFIX))
}

/// AWS icons whose name holds `text`, or whose service does in full, shortest first.
pub fn aws_matches(text: &str) -> Vec<&'static str> {
    let services = AWS_SHORT_NAMES.lines().filter_map(|line| line.split_once(' '));
    let known: Vec<_> = services.filter(|(full, _)| full.contains(text)).map(|(_, short)| short).collect();
    let mut found: Vec<_> = aws_names().filter(|name| name.contains(text) || known.contains(name)).collect();
    found.sort_by_key(|name| (name.len(), *name));
    found
}

fn aws(name: &str) -> Option<Icon> {
    let opening = format!("<symbol id=\"{name}\" viewBox=\"0 0 ");
    let line = AWS_ICONS.lines().find(|line| line.starts_with(&opening))?;
    let size = line[opening.len()..].split(' ').next()?.parse().ok()?;
    Some(Icon::Colored { shapes: inner(line, "</symbol>")?, size })
}

/// What an element holds, between its opening tag and `closing`.
fn inner(svg: &'static str, closing: &str) -> Option<&'static str> {
    Some(svg[svg.find('>')? + 1..svg.rfind(closing)?].trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_aws_icon_can_be_found() {
        assert!(aws_names().count() > 700);
        assert!(aws_names().step_by(40).all(|name| find(&format!("aws/{name}")).is_some()));
    }

    #[test]
    fn a_service_is_found_by_its_full_name() {
        for line in AWS_SHORT_NAMES.lines() {
            let (full, short) = line.split_once(' ').unwrap();
            assert_eq!(aws_matches(full)[0], short);
        }
        assert_eq!(aws_matches("simple-queue"), ["sqs"]);
    }
}
