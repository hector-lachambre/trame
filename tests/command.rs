//! The command line: what it writes, what it prints, and how it ends.

use std::path::PathBuf;
use std::process::{Command, Output};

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
