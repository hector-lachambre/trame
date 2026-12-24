//! The groups of an AWS diagram, as the official icon deck draws them.

use crate::model::Stroke;

/// A preset group: its keyword, the title it takes when the author gives none, and its look.
#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub keyword: &'static str,
    pub title: &'static str,
    /// The AWS Cloud takes the colour of the text.
    pub color: Option<&'static str>,
    pub stroke: Stroke,
    pub icon: Option<&'static str>,
}

const TEAL: Option<&str> = Some("#00A4A6");
const GREEN: Option<&str> = Some("#7AA116");
const ORANGE: Option<&str> = Some("#ED7100");
const PURPLE: Option<&str> = Some("#8C4FFF");
const PINK: Option<&str> = Some("#E7157B");
const RED: Option<&str> = Some("#DD344C");
const GREY: Option<&str> = Some("#7D8998");

#[rustfmt::skip]
pub const FRAMES: [Frame; 12] = [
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
pub const GENERIC: Frame = frame("group", "", GREY, Stroke::Dashed, None);

const fn frame(
    keyword: &'static str,
    title: &'static str,
    color: Option<&'static str>,
    stroke: Stroke,
    icon: Option<&'static str>,
) -> Frame {
    Frame { keyword, title, color, stroke, icon }
}

pub fn frame_of(keyword: &str) -> Option<&'static Frame> {
    FRAMES.iter().find(|frame| frame.keyword == keyword)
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
