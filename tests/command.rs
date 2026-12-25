//! The command line: what it writes, what it prints, and how it ends.

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const SOURCE: &str = "architecture \"Shop\"\nservice api\nstore orders\napi -> orders\n";

/// A folder of its own for each test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("command-{name}"));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn write(&self, name: &str, content: &str) {
        std::fs::write(self.0.join(name), content).unwrap();
    }

    fn holds(&self, name: &str) -> bool {
        self.0.join(name).exists()
    }

    fn run(&self, arguments: &[&str]) -> (bool, String, String) {
        let Output { status, stdout, stderr } =
            Command::new(env!("CARGO_BIN_EXE_trame")).current_dir(&self.0).args(arguments).output().unwrap();
        (status.success(), String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap())
    }
}

#[test]
fn a_build_writes_the_drawing_and_its_lock() {
    let folder = Folder::new("build");
    folder.write("shop.trame", SOURCE);
    assert_eq!(folder.run(&["build", "shop.trame"]), (true, "shop.svg\nshop.trame.lock\n".into(), String::new()));
    // The composition is kept, so the lock is not written again.
    assert_eq!(folder.run(&["build", "shop.trame"]).1, "shop.svg\n");
    assert_eq!(folder.run(&["build", "--recompose", "shop.trame"]).1, "shop.svg\nshop.trame.lock\n");
    let (succeeded, printed, _) = folder.run(&["build", "shop.trame", "--png", "--out", "new/deep"]);
    assert!(succeeded && folder.holds("new/deep/shop.svg") && folder.holds("new/deep/shop.png"), "{printed}");
}

#[test]
fn a_new_source_compiles_and_never_replaces_another_one() {
    let folder = Folder::new("new");
    // The kinds are those that a mistake names.
    let (succeeded, _, errors) = folder.run(&["new", "spaceship", "plan.trame"]);
    assert!(!succeeded && !folder.holds("plan.trame") && errors.contains("`spaceship` is not a kind"), "{errors}");
    let kinds: Vec<&str> = errors.split("The kinds are ").nth(1).unwrap().split('`').skip(1).step_by(2).collect();
    assert!(kinds.len() >= 16, "{kinds:?}");
    for kind in kinds {
        let source = format!("new/{kind}.trame");
        assert_eq!(folder.run(&["new", kind, &source]), (true, format!("{source}\n"), String::new()));
        assert_eq!(folder.run(&["check", &source]), (true, String::new(), String::new()), "{kind}");
    }
    assert!(folder.run(&["new", "erd", "model.trame"]).2.contains("did you mean `entities`?"));
    folder.write("shop.trame", SOURCE);
    let (succeeded, _, errors) = folder.run(&["new", "tree", "shop.trame"]);
    assert!(!succeeded && errors.contains("shop.trame exists already"), "{errors}");
    assert_eq!(std::fs::read_to_string(folder.0.join("shop.trame")).unwrap(), SOURCE);
}

#[test]
fn one_mistake_does_not_stop_the_others() {
    let folder = Folder::new("mistakes");
    folder.write("wrong.trame", "architecture \"T\"\nservise a");
    folder.write("shop.trame", SOURCE);
    let (succeeded, printed, errors) = folder.run(&["build", "missing.trame", "wrong.trame", "shop.trame"]);
    assert!(!succeeded && folder.holds("shop.svg") && !folder.holds("wrong.svg"), "{printed}");
    assert!(errors.contains("cannot read missing.trame") && errors.contains("wrong.trame:2:1"), "{errors}");
}

#[test]
fn a_check_writes_nothing() {
    let folder = Folder::new("check");
    folder.write("shop.trame", SOURCE);
    folder.write("wrong.trame", "architecture \"T\"");
    assert_eq!(folder.run(&["check", "shop.trame"]), (true, String::new(), String::new()));
    assert!(!folder.run(&["check", "shop.trame", "wrong.trame"]).0);
    assert!(!folder.holds("shop.svg") && !folder.holds("shop.trame.lock"));
    assert!(!folder.run(&["check"]).0, "a pattern that matches no file is a mistake");
}

#[test]
fn a_check_finds_the_drawings_that_are_not_up_to_date() {
    let folder = Folder::new("up-to-date");
    let check = || folder.run(&["check", "--up-to-date", "shop.trame"]);
    let is_refused = |state: &str| {
        let (succeeded, printed, errors) = check();
        assert!(!succeeded && printed.is_empty(), "{printed}");
        assert!(errors.contains(state) && errors.contains("`trame build shop.trame`"), "{errors}");
    };
    folder.write("shop.trame", SOURCE);
    is_refused("shop.svg does not exist");
    assert!(folder.run(&["build", "shop.trame"]).0);
    assert_eq!(check(), (true, String::new(), String::new()));
    let svg = std::fs::read_to_string(folder.0.join("shop.svg")).unwrap();
    folder.write("shop.svg", &svg.replace('\n', "\r\n"));
    assert!(check().0, "the ends of the lines do not matter");

    folder.write("shop.trame", &SOURCE.replace("Shop", "Store"));
    is_refused("shop.svg is not up to date");
    folder.write("shop.trame", SOURCE);
    std::fs::remove_file(folder.0.join("shop.trame.lock")).unwrap();
    is_refused("shop.svg is not up to date");
}

#[test]
fn a_grid_can_be_pasted_in_its_source() {
    let folder = Folder::new("grid");
    folder.write("shop.trame", SOURCE);
    let (succeeded, grid, _) = folder.run(&["grid", "shop.trame"]);
    assert!(succeeded && grid.starts_with("grid {\n"), "{grid}");
    folder.write("fixed.trame", &format!("{SOURCE}{grid}"));
    assert_eq!(folder.run(&["grid", "fixed.trame"]).1, grid);
    assert_eq!(folder.run(&["build", "fixed.trame"]).1, "fixed.svg\n", "a source with a grid needs no lock");
}

#[test]
fn icons_are_searched_by_name() {
    let folder = Folder::new("icons");
    let (succeeded, names, _) = folder.run(&["icons", "aws", "api", "gateway"]);
    assert!(succeeded && names.lines().any(|name| name == "aws/api-gateway"), "{names}");
    assert!(folder.run(&["icons"]).1.lines().any(|name| name == "browser"));
    let (succeeded, names, errors) = folder.run(&["icons", "zeppelin"]);
    assert!(!succeeded && names.is_empty() && errors.contains("`zeppelin`"), "{errors}");
}

#[test]
fn a_scale_that_gives_no_picture_is_refused() {
    let folder = Folder::new("scale");
    folder.write("shop.trame", SOURCE);
    for scale in ["0", "-1", "nan", "inf", "100000"] {
        let (succeeded, _, errors) = folder.run(&["build", "shop.trame", "--png", &format!("--scale={scale}")]);
        assert!(!succeeded && errors.starts_with("error:") && !folder.holds("shop.png"), "{scale}: {errors}");
    }
}

#[test]
fn a_save_compiles_again() {
    let folder = Folder::new("watch");
    folder.write("shop.trame", SOURCE);
    folder.write("other.trame", SOURCE);
    let mut watcher = Command::new(env!("CARGO_BIN_EXE_trame"));
    watcher.current_dir(&folder.0).args(["watch", "shop.trame"]).stdout(Stdio::null()).stderr(Stdio::null());
    let mut watcher = watcher.spawn().unwrap();
    let start = Instant::now();
    let mut wait = |title: &str| {
        let drawing = folder.0.join("shop.svg");
        while !std::fs::read_to_string(&drawing).is_ok_and(|svg| svg.contains(&format!(">{title}</text>"))) {
            let is_running = watcher.try_wait().unwrap().is_none();
            if !is_running || start.elapsed() > Duration::from_secs(60) {
                watcher.kill().unwrap();
                panic!("`{title}` was never drawn");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    wait("Shop");
    folder.write("shop.trame", &SOURCE.replace("Shop", "Market"));
    wait("Market");
    // An editor writes another file, then gives it the name of the source. A mistake on the way stops nothing.
    folder.write("shop.trame", "architecture");
    folder.write("shop.trame.new", &SOURCE.replace("Shop", "Store"));
    std::fs::rename(folder.0.join("shop.trame.new"), folder.0.join("shop.trame")).unwrap();
    wait("Store");
    assert!(!folder.holds("other.svg"));
    watcher.kill().unwrap();
    watcher.wait().unwrap();
}

#[test]
fn a_warning_does_not_fail() {
    let folder = Folder::new("warning");
    let source = "sankey \"T\"\nnode a\nnode b\nnode c\na -> b 5\nb -> c 4\n";
    folder.write("flows.trame", source);
    for command in ["build", "check"] {
        let (succeeded, _, errors) = folder.run(&[command, "flows.trame"]);
        assert!(succeeded && errors.starts_with("warning: `b` receives 5 and sends 4"), "{errors}");
    }
}

#[test]
fn a_mistake_is_shown_in_the_version_that_has_it() {
    let folder = Folder::new("versions");
    folder.write("v1.trame", SOURCE);
    folder.write("v2.trame", "architecture \"Shop\"\nservise api");
    let (succeeded, _, errors) = folder.run(&["diff", "v1.trame", "v2.trame"]);
    assert!(!succeeded && errors.contains("v2.trame:2:1"), "{errors}");
    let (succeeded, _, errors) = folder.run(&["diff", "v2.trame", "v1.trame"]);
    assert!(!succeeded && errors.contains("v2.trame:2:1"), "{errors}");
}
