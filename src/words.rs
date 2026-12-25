//! The words that the drawings hold without being in their source: the dates, the headers and the legends.

use crate::model::Change;

/// The language of these words. The texts of the source are drawn as they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    English,
    French,
}

/// One of these for each language.
#[derive(Debug)]
pub struct Words {
    pub months: [&'static str; 12],
    pub short_months: [&'static str; 12],
    pub first_of_month: &'static str,
    /// Between two months, two years or two times.
    pub to: &'static str,
    /// Between two days.
    pub to_day: &'static str,
    /// The first letter of a quarter: `Q1`.
    pub quarter: &'static str,
    /// Each unit of time, alone then in numbers.
    pub day: [&'static str; 2],
    pub week: [&'static str; 2],
    pub years: &'static str,
    pub months_long: &'static str,
    pub days_long: &'static str,
    pub hours: &'static str,
    pub minutes: &'static str,
    /// Before a duration that is rounded down, where the scale is cut: it has to be short.
    pub over: &'static str,
    pub decimal_point: char,
    pub critical_path: &'static str,
    pub with_slack: &'static str,
    /// The same, when it is counted in days.
    pub with_slack_in_days: &'static str,
    /// After a number of days.
    pub of_slack: &'static str,
    /// Before the names of the tasks that another one waits for.
    pub after: &'static str,
    /// When several tasks finish a schedule together.
    pub end: &'static str,
    added: &'static str,
    removed: &'static str,
    changed: &'static str,
}

const ENGLISH: Words = Words {
    months: [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    short_months: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    first_of_month: "1",
    to: "to",
    to_day: "to",
    quarter: "Q",
    day: ["Day", "Days"],
    week: ["Week", "Weeks"],
    years: "years",
    months_long: "months",
    days_long: "days",
    hours: "hours",
    minutes: "minutes",
    over: "over",
    decimal_point: '.',
    critical_path: "Critical path",
    with_slack: "With slack",
    with_slack_in_days: "With slack, in working days",
    of_slack: "of slack",
    after: "After",
    end: "End of the project",
    added: "Added",
    removed: "Removed",
    changed: "Changed",
};

const FRENCH: Words = Words {
    months: [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ],
    short_months: ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."],
    first_of_month: "1er",
    to: "à",
    to_day: "au",
    quarter: "T",
    day: ["Jour", "Jours"],
    week: ["Semaine", "Semaines"],
    years: "ans",
    months_long: "mois",
    days_long: "jours",
    hours: "heures",
    minutes: "minutes",
    over: ">",
    decimal_point: ',',
    critical_path: "Chemin critique",
    with_slack: "Avec marge",
    with_slack_in_days: "Avec marge, en jours ouvrés",
    of_slack: "de marge",
    after: "Après",
    end: "Fin du projet",
    added: "Ajouté",
    removed: "Supprimé",
    changed: "Modifié",
};

impl Language {
    /// Their codes, as a source and an SVG write them.
    pub const CODES: &'static [&'static str] = &["en", "fr"];

    /// The language that has this code, English without any.
    pub fn of(code: Option<&str>) -> Self {
        if code == Some("fr") { Self::French } else { Self::English }
    }

    pub fn words(self) -> &'static Words {
        match self {
            Self::English => &ENGLISH,
            Self::French => &FRENCH,
        }
    }
}

impl Words {
    pub fn change(&self, change: Change) -> &'static str {
        match change {
            Change::Added => self.added,
            Change::Removed => self.removed,
            Change::Changed => self.changed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_has_a_code() {
        for (code, language) in Language::CODES.iter().zip([Language::English, Language::French]) {
            assert_eq!(Language::of(Some(code)), language);
        }
        assert_eq!(Language::of(None), Language::English);
    }
}
