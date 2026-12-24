//! The files that come with a source: a composition that a merge has damaged, and the themes people write.

mod common;

use std::path::Path;

use common::Random;
use trame::{Options, compile};

const SOURCE: &str = "architecture \"Shop\"
service web
service api
store orders
web -> api \"calls\"
api -> orders \"writes\"
";

#[test]
fn a_damaged_composition_never_changes_what_is_drawn() {
    let compiled = |lock: Option<&str>| {
        let options = Options { lock: lock.map(str::to_owned), ..Options::default() };
        compile(SOURCE, Path::new("."), &options).unwrap_or_else(|error| panic!("{lock:?}: {}", error.message))
    };
    let first = compiled(None);
    let lock = first.lock.expect("a composition is found");
    let added = [
        lock.replace("grid {", "service intruder\ngrid {"),
        format!("{lock}service intruder\n"),
        format!("{lock}web -> orders\n"),
        lock.replace("grid {", "grid {\n  intruder"),
        lock.replace('}', "}\nservice intruder {"),
    ];
    for damaged in added {
        let drawing = compiled(Some(&damaged));
        assert_eq!(drawing.svg, first.svg, "{damaged}");
        assert!(drawing.lock.is_some(), "the lock is written again: {damaged}");
    }
    for seed in 0..24 {
        let random = &mut Random(u64::wrapping_mul(seed, 0x9E37_79B9) + 11);
        let mut letters: Vec<char> = lock.chars().collect();
        for _ in 0..1 + random.below(3) {
            let at = random.below(letters.len());
            match random.below(3) {
                0 => drop(letters.remove(at)),
                1 => letters.insert(at, letters[random.below(letters.len())]),
                _ => letters.truncate(at.max(1)),
            }
        }
        let drawing = compiled(Some(&letters.iter().collect::<String>()));
        let (_, texts) = common::texts(&drawing.svg);
        let mut texts: Vec<_> = texts.into_iter().map(|text| text.content).collect();
        texts.sort();
        assert_eq!(texts, ["API", "Orders", "Shop", "Web", "calls", "writes"]);
    }
}

/// The message about a theme file made from the light one.
fn refused(name: &str, change: impl Fn(&str) -> String) -> String {
    let folder = std::env::temp_dir().join(format!("trame-theme-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let light = std::fs::read_to_string("themes/light.toml").unwrap();
    std::fs::write(folder.join("theme.toml"), change(&light)).unwrap();
    let options = Options { theme: Some("theme.toml".to_owned()), ..Options::default() };
    let result = compile(SOURCE, &folder, &options);
    std::fs::remove_dir_all(&folder).unwrap();
    result.expect_err("the theme is refused").message
}

#[test]
fn a_theme_only_holds_colours_that_can_be_read() {
    let light = std::fs::read_to_string("themes/light.toml").unwrap();
    let keys: Vec<&str> =
        light.lines().filter_map(|line| line.split_once(" = \"").map(|(key, _)| key.trim())).collect();
    assert!(keys.len() > 15, "{keys:?}");
    let with = |key: &str, value: &str| {
        let line = |line: &str| {
            if line.starts_with(&format!("{key} ")) { format!("{key} = {value}") } else { line.to_owned() }
        };
        light.lines().map(line).collect::<Vec<_>>().join("\n")
    };
    for key in keys {
        for value in ["\"red\"", "\"#12345\"", "\"#+1+2+3\"", "'#000000\"/><script>'", "\"\""] {
            let message = refused(key, |_| with(key, value));
            assert!(message.contains(&format!("`{key}` is")), "{key} = {value}: {message}");
        }
        let without = |light: &str| {
            light.lines().filter(|line| !line.starts_with(&format!("{key} "))).collect::<Vec<_>>().join("\n")
        };
        assert!(refused(key, without).contains("missing field"), "{key}");
    }
    assert!(refused("group", |light| light.replacen("groups = [", "groups = [\"blue\", ", 1)).contains("`groups` is"));
    assert!(refused("pale", |_| with("ink", "\"#CCCCCC\"")).contains("hard to read: `ink`"));
    assert!(refused("unknown", |light| format!("{light}\nshadow = \"#000000\"")).contains("unknown field `shadow`"));
    assert!(refused("list", |_| with("ink", "[\"#000000\"]")).contains("not valid"));
    assert!(refused("syntax", |light| format!("{light}\n[")).contains("not valid"));
}
