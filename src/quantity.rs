//! What a link carries: exact decimal numbers, so that a total never shows a rounding error.

use std::fmt;
use std::iter::Sum;

use crate::diagnostic::{Diagnostic, Result, Span};
use crate::words::Words;

/// Digits kept after the point, and allowed before it.
const DECIMALS: usize = 6;
const DIGITS: usize = 12;
const ONE: u128 = 10_u128.pow(DECIMALS as u32);
/// From this many digits on, the number is grouped by thousands.
const GROUPED: usize = 5;
/// A narrow space, where a line never breaks.
const SEPARATOR: char = '\u{202F}';

/// A positive number, in millionths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Quantity(u128);

impl Quantity {
    pub fn parse(word: &str, span: Span) -> Result<Self> {
        let (whole, fraction) = word.split_once('.').unwrap_or((word, "0"));
        if [whole, fraction].iter().any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit())) {
            return Err(Diagnostic::at(span, format!("`{word}` is not a quantity"))
                .help("write a plain number, such as `46` or `12.5`"));
        }
        if whole.len() > DIGITS || fraction.len() > DECIMALS {
            return Err(Diagnostic::at(span, format!("`{word}` has too many digits"))
                .help(format!("{DIGITS} before the point and {DECIMALS} after it are enough with the right unit")));
        }
        let digits = format!("{whole}{fraction:0<DECIMALS$}");
        Ok(Self(digits.parse().expect("the digits are checked")))
    }

    pub fn value(self) -> f64 {
        self.0 as f64 / ONE as f64
    }

    /// The same number, for the reader.
    pub fn write(self, words: &Words) -> String {
        self.to_string().replace('.', &words.decimal_point.to_string())
    }

    /// The same number, as an author writes it.
    pub fn source(self) -> String {
        self.to_string().replace(SEPARATOR, "")
    }

    pub fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub fn abs_diff(self, other: Self) -> Self {
        Self(self.0.abs_diff(other.0))
    }
}

impl Sum for Quantity {
    fn sum<I: Iterator<Item = Self>>(quantities: I) -> Self {
        Self(quantities.map(|quantity| quantity.0).sum())
    }
}

impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let whole = (self.0 / ONE).to_string();
        for (at, digit) in whole.char_indices() {
            if at > 0 && whole.len() >= GROUPED && (whole.len() - at).is_multiple_of(3) {
                write!(f, "{SEPARATOR}")?;
            }
            write!(f, "{digit}")?;
        }
        let fraction = format!("{:0DECIMALS$}", self.0 % ONE);
        match fraction.trim_end_matches('0') {
            "" => Ok(()),
            fraction => write!(f, ".{fraction}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quantity(word: &str) -> Result<Quantity> {
        Quantity::parse(word, Span::default())
    }

    #[test]
    fn totals_are_exact() {
        let total: Quantity = ["0.1", "0.2", "12.50"].into_iter().map(|word| quantity(word).unwrap()).sum();
        assert_eq!(total.to_string(), "12.8");
        let total: Quantity = (0..1000).map(|_| quantity("0.001").unwrap()).sum();
        assert_eq!(total.to_string(), "1");
    }

    #[test]
    fn thousands_are_grouped_from_five_digits_on() {
        let written = |word| quantity(word).unwrap().to_string();
        assert_eq!(written("9999.5"), "9999.5");
        assert_eq!(written("12345"), "12\u{202F}345");
        assert_eq!(written("1234567.000001"), "1\u{202F}234\u{202F}567.000001");
    }

    #[test]
    fn a_quantity_can_be_as_long_as_the_message_says() {
        let longest = quantity("999999999999.999999").unwrap();
        assert_eq!(longest.source(), "999999999999.999999");
        assert_eq!(quantity("12.5").unwrap().value(), 12.5);
    }

    #[test]
    fn only_plain_numbers_are_quantities() {
        for word in ["", ".5", "5.", "1e3", "46k", "1.2.3", "1_000", "0.0000001", "1234567890123"] {
            assert!(quantity(word).is_err(), "{word}");
        }
    }
}
