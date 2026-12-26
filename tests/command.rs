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
            Command::new(env!("CARGO_BIN_EXE_d6s")).current_dir(&self.0).args(arguments).output().unwrap();
        (status.success(), String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap())
    }
}

#[test]
fn a_build_writes_the_drawing_and_its_lock() {
    let folder = Folder::new("build");
    folder.write("shop.d6s", SOURCE);
    assert_eq!(folder.run(&["build", "shop.d6s"]), (true, "shop.svg\nshop.d6s.lock\n".into(), String::new()));
    // The composition is kept, so the lock is not written again.
    assert_eq!(folder.run(&["build", "shop.d6s"]).1, "shop.svg\n");
    assert_eq!(folder.run(&["build", "--recompose", "shop.d6s"]).1, "shop.svg\nshop.d6s.lock\n");
    let (succeeded, printed, _) = folder.run(&["build", "shop.d6s", "--png", "--out", "new/deep"]);
    assert!(succeeded && folder.holds("new/deep/shop.svg") && folder.holds("new/deep/shop.png"), "{printed}");
}

/// The extension of the sources until version 0.13.
#[test]
fn a_source_of_the_former_name_still_compiles() {
    let folder = Folder::new("former");
    folder.write("shop.trame", SOURCE);
    assert_eq!(folder.run(&["build", "shop.trame"]), (true, "shop.svg\nshop.trame.lock\n".into(), String::new()));
    assert_eq!(folder.run(&["check", "--up-to-date", "shop.trame"]), (true, String::new(), String::new()));
}

#[test]
fn a_new_source_compiles_and_never_replaces_another_one() {
    let folder = Folder::new("new");
    // The kinds are those that a mistake names.
    let (succeeded, _, errors) = folder.run(&["new", "spaceship", "plan.d6s"]);
    assert!(!succeeded && !folder.holds("plan.d6s") && errors.contains("`spaceship` is not a kind"), "{errors}");
    let kinds: Vec<&str> = errors.split("The kinds are ").nth(1).unwrap().split('`').skip(1).step_by(2).collect();
    assert!(kinds.len() >= 16, "{kinds:?}");
    for kind in kinds {
        let source = format!("new/{kind}.d6s");
        assert_eq!(folder.run(&["new", kind, &source]), (true, format!("{source}\n"), String::new()));
        assert_eq!(folder.run(&["check", &source]), (true, String::new(), String::new()), "{kind}");
    }
    assert!(folder.run(&["new", "erd", "model.d6s"]).2.contains("did you mean `entities`?"));
    folder.write("shop.d6s", SOURCE);
    let (succeeded, _, errors) = folder.run(&["new", "tree", "shop.d6s"]);
    assert!(!succeeded && errors.contains("shop.d6s exists already"), "{errors}");
    assert_eq!(std::fs::read_to_string(folder.0.join("shop.d6s")).unwrap(), SOURCE);
}

#[test]
fn one_mistake_does_not_stop_the_others() {
    let folder = Folder::new("mistakes");
    folder.write("wrong.d6s", "architecture \"T\"\nservise a");
    folder.write("shop.d6s", SOURCE);
    let (succeeded, printed, errors) = folder.run(&["build", "missing.d6s", "wrong.d6s", "shop.d6s"]);
    assert!(!succeeded && folder.holds("shop.svg") && !folder.holds("wrong.svg"), "{printed}");
    assert!(errors.contains("cannot read missing.d6s") && errors.contains("wrong.d6s:2:1"), "{errors}");
}

#[test]
fn a_check_writes_nothing() {
    let folder = Folder::new("check");
    folder.write("shop.d6s", SOURCE);
    folder.write("wrong.d6s", "architecture \"T\"");
    assert_eq!(folder.run(&["check", "shop.d6s"]), (true, String::new(), String::new()));
    assert!(!folder.run(&["check", "shop.d6s", "wrong.d6s"]).0);
    assert!(!folder.holds("shop.svg") && !folder.holds("shop.d6s.lock"));
    assert!(!folder.run(&["check"]).0, "a pattern that matches no file is a mistake");
}

#[test]
fn a_check_finds_the_drawings_that_are_not_up_to_date() {
    let folder = Folder::new("up-to-date");
    let check = || folder.run(&["check", "--up-to-date", "shop.d6s"]);
    let is_refused = |state: &str| {
        let (succeeded, printed, errors) = check();
        assert!(!succeeded && printed.is_empty(), "{printed}");
        assert!(errors.contains(state) && errors.contains("`d6s build shop.d6s`"), "{errors}");
    };
    folder.write("shop.d6s", SOURCE);
    is_refused("shop.svg does not exist");
    assert!(folder.run(&["build", "shop.d6s"]).0);
    assert_eq!(check(), (true, String::new(), String::new()));
    let svg = std::fs::read_to_string(folder.0.join("shop.svg")).unwrap();
    folder.write("shop.svg", &svg.replace('\n', "\r\n"));
    assert!(check().0, "the ends of the lines do not matter");

    folder.write("shop.d6s", &SOURCE.replace("Shop", "Store"));
    is_refused("shop.svg is not up to date");
    folder.write("shop.d6s", SOURCE);
    std::fs::remove_file(folder.0.join("shop.d6s.lock")).unwrap();
    is_refused("shop.svg is not up to date");
}

#[test]
fn a_grid_can_be_pasted_in_its_source() {
    let folder = Folder::new("grid");
    folder.write("shop.d6s", SOURCE);
    let (succeeded, grid, _) = folder.run(&["grid", "shop.d6s"]);
    assert!(succeeded && grid.starts_with("grid {\n"), "{grid}");
    folder.write("fixed.d6s", &format!("{SOURCE}{grid}"));
    assert_eq!(folder.run(&["grid", "fixed.d6s"]).1, grid);
    assert_eq!(folder.run(&["build", "fixed.d6s"]).1, "fixed.svg\n", "a source with a grid needs no lock");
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
    folder.write("shop.d6s", SOURCE);
    for scale in ["0", "-1", "nan", "inf", "100000"] {
        let (succeeded, _, errors) = folder.run(&["build", "shop.d6s", "--png", &format!("--scale={scale}")]);
        assert!(!succeeded && errors.starts_with("error:") && !folder.holds("shop.png"), "{scale}: {errors}");
    }
}

#[test]
fn a_save_compiles_again() {
    let folder = Folder::new("watch");
    folder.write("shop.d6s", SOURCE);
    folder.write("other.d6s", SOURCE);
    let mut watcher = Command::new(env!("CARGO_BIN_EXE_d6s"));
    watcher.current_dir(&folder.0).args(["watch", "shop.d6s"]).stdout(Stdio::null()).stderr(Stdio::null());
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
    folder.write("shop.d6s", &SOURCE.replace("Shop", "Market"));
    wait("Market");
    // An editor writes another file, then gives it the name of the source. A mistake on the way stops nothing.
    folder.write("shop.d6s", "architecture");
    folder.write("shop.d6s.new", &SOURCE.replace("Shop", "Store"));
    std::fs::rename(folder.0.join("shop.d6s.new"), folder.0.join("shop.d6s")).unwrap();
    wait("Store");
    assert!(!folder.holds("other.svg"));
    watcher.kill().unwrap();
    watcher.wait().unwrap();
}

#[test]
fn a_warning_does_not_fail() {
    let folder = Folder::new("warning");
    let source = "sankey \"T\"\nnode a\nnode b\nnode c\na -> b 5\nb -> c 4\n";
    folder.write("flows.d6s", source);
    for command in ["build", "check"] {
        let (succeeded, _, errors) = folder.run(&[command, "flows.d6s"]);
        assert!(succeeded && errors.starts_with("warning: `b` receives 5 and sends 4"), "{errors}");
    }
}

#[test]
fn a_mistake_is_shown_in_the_version_that_has_it() {
    let folder = Folder::new("versions");
    folder.write("v1.d6s", SOURCE);
    folder.write("v2.d6s", "architecture \"Shop\"\nservise api");
    let (succeeded, _, errors) = folder.run(&["diff", "v1.d6s", "v2.d6s"]);
    assert!(!succeeded && errors.contains("v2.d6s:2:1"), "{errors}");
    let (succeeded, _, errors) = folder.run(&["diff", "v2.d6s", "v1.d6s"]);
    assert!(!succeeded && errors.contains("v2.d6s:2:1"), "{errors}");
}
