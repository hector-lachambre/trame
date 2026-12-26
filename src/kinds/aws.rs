//! The groups of an AWS diagram, as the official icon deck draws them.

use super::Kind;
use crate::grammar::*;
use crate::graph::{Frames, Profile, Traits};
use crate::model::{Frame, Role, Stroke};

pub static KIND: Kind = Kind {
    name: "aws",
    help: "An AWS architecture, with the official icons and frames",
    page: include_str!("../../docs/kinds/aws.md"),
    grammar: GRAMMAR,
    traits: Traits {
        weights: Profile { alike_groups: true, twins: 150.0, ..Profile::STANDARD },
        frames: Frames::TIGHT,
        ..Traits::STANDARD
    },
    ..Kind::GRAPH
};

const GRAMMAR: Grammar = Grammar {
    aliases: &["cloud"],
    // The colours of AWS already tell the services apart, so nothing is highlighted.
    options: &[DELTA, NUMBERED, SUBTITLE, LANGUAGE, THEME, LINKS, LEGEND_DASHED],
    keywords: &[
        &[
            icon(
                "service",
                Icon::Required("name the AWS service: `[icon: aws/lambda]`. `d6s icons aws` lists them"),
                "A service of AWS, that its icon names",
            ),
            icon("person", Icon::Default("aws/user"), "Someone who uses the system"),
            icon("external", Icon::Default("aws/generic-application"), "A system outside of AWS"),
            Keyword { meaning: Meaning::Group(Some(&GENERIC)), ..GROUP },
            GRID,
        ],
        &GROUPS,
    ],
    hints: &[
        ("store", "write `service` and name what it is with an icon: `service orders [icon: aws/dynamodb]`"),
        ("queue", "write `service` and name what it is with an icon: `service orders [icon: aws/sqs]`"),
    ],
    ..Grammar::GRAPH
};

const fn icon(word: &'static str, icon: Icon, help: &'static str) -> Keyword {
    Keyword { options: &[DESCRIPTION, ICON], ..element(word, Role::Icon, icon, help) }
}

/// One statement for each preset group.
const GROUPS: [Keyword; FRAMES.len()] = {
    let mut groups = [GROUP; FRAMES.len()];
    let mut i = 0;
    while i < FRAMES.len() {
        let frame = &FRAMES[i];
        groups[i] = Keyword { word: frame.keyword, help: frame.title, meaning: Meaning::Group(Some(frame)), ..GROUP };
        i += 1;
    }
    groups
};

const TEAL: Option<&str> = Some("#00A4A6");
const GREEN: Option<&str> = Some("#7AA116");
const ORANGE: Option<&str> = Some("#ED7100");
const PURPLE: Option<&str> = Some("#8C4FFF");
const PINK: Option<&str> = Some("#E7157B");
const RED: Option<&str> = Some("#DD344C");
const GREY: Option<&str> = Some("#7D8998");

#[rustfmt::skip]
static FRAMES: [Frame; 12] = [
    frame("cloud", "AWS Cloud", None, Stroke::Solid, Some("aws/group-aws-cloud-logo")),
    frame("account", "AWS account", PINK, Stroke::Solid, Some("aws/group-aws-account")),
    frame("region", "Region", TEAL, Stroke::Dotted, Some("aws/group-region")),
    frame("zone", "Availability Zone", TEAL, Stroke::Dashed, None),
    frame("vpc", "Virtual private cloud (VPC)", PURPLE, Stroke::Solid, Some("aws/group-virtual-private-cloud-vpc")),
    frame("public-subnet", "Public subnet", GREEN, Stroke::Solid, Some("aws/group-public-subnet")),
    frame("private-subnet", "Private subnet", TEAL, Stroke::Solid, Some("aws/group-private-subnet")),
    frame("security-group", "Security group", RED, Stroke::Solid, None),
    frame("auto-scaling-group", "Auto Scaling group", ORANGE, Stroke::Dashed, Some("aws/group-auto-scaling-group")),
    frame("instance", "EC2 instance contents", ORANGE, Stroke::Solid, Some("aws/group-ec2-instance-contents")),
    frame("data-center", "Corporate data center", GREY, Stroke::Solid, Some("aws/group-corporate-data-center")),
    frame("server", "Server contents", GREY, Stroke::Solid, Some("aws/group-server-contents")),
];

/// What `group` gives in an AWS diagram.
static GENERIC: Frame = frame("group", "", GREY, Stroke::Dashed, None);

const fn frame(
    keyword: &'static str,
    title: &'static str,
    color: Option<&'static str>,
    stroke: Stroke,
    icon: Option<&'static str>,
) -> Frame {
    Frame { keyword, title, color, stroke, icon }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_group_icon_exists() {
        for icon in FRAMES.iter().filter_map(|frame| frame.icon) {
            assert!(crate::icons::find(icon).is_some(), "{icon}");
        }
    }
}
