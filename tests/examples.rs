//! The examples are compiled again and compared byte for byte with the committed files.
//! After a deliberate change of the drawing: `cargo run --release -- build --recompose examples/*.trame`.

use std::path::{Path, PathBuf};

use trame::{Options, compile};

const PARTS: usize = 8;

fn sources() -> Vec<PathBuf> {
    let files = std::fs::read_dir("examples").unwrap().map(|entry| entry.unwrap().path());
    let mut sources: Vec<_> = files.filter(|path| path.extension().is_some_and(|e| e == "trame")).collect();
    sources.sort();
    assert!(sources.len() >= PARTS);
    sources
}

fn assert_up_to_date(path: &Path) {
    let read = |path: &Path| std::fs::read_to_string(path).unwrap();
    let draw = |options: &Options| compile(&read(path), Path::new("examples"), options).unwrap();
    let expected = read(&path.with_extension("svg"));
    let found = draw(&Options::default());
    assert!(found.svg == expected, "{} has changed", path.display());
    let committed = path.with_extension("trame.lock");
    assert_eq!(found.lock.is_some(), committed.exists(), "{}", committed.display());
    if let Some(lock) = found.lock {
        assert!(lock == read(&committed), "{} has changed", committed.display());
        let kept = draw(&Options { lock: Some(lock), ..Options::default() });
        assert!(kept.svg == expected, "{} gives another drawing", committed.display());
        assert!(kept.lock.is_none());
    }
}

/// The sheet of the documentation shows each built-in icon with its own name, in both themes.
#[test]
fn the_sheet_of_icons_is_complete() {
    let sheet = Path::new("docs/images/icons.trame");
    assert_up_to_date(sheet);
    let source = std::fs::read_to_string(sheet).unwrap();
    let names = trame::icon_names(false, "");
    for name in &names {
        assert!(source.contains(&format!("\"{name}\" [icon: {name}]")), "`{name}` is not on the sheet");
    }
    assert_eq!(source.matches("[icon: ").count(), names.len());
    let dark = Options { theme: Some("dark".to_owned()), ..Options::default() };
    let expected = std::fs::read_to_string("docs/images/dark/icons.svg").unwrap();
    assert!(compile(&source, Path::new("docs/images"), &dark).unwrap().svg == expected, "the dark sheet has changed");
}

/// One test for each part, so that they run side by side.
macro_rules! parts {
    ($($name:ident: $part:expr),*) => {
        $(#[test]
        fn $name() {
            sources().iter().skip($part).step_by(PARTS).for_each(|path| assert_up_to_date(path));
        })*
    };
}

parts!(
    up_to_date_0: 0,
    up_to_date_1: 1,
    up_to_date_2: 2,
    up_to_date_3: 3,
    up_to_date_4: 4,
    up_to_date_5: 5,
    up_to_date_6: 6,
    up_to_date_7: 7
);
