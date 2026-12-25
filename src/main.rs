mod server;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::Duration;

use clap::{Args, Parser, Subcommand};
use notify::{RecursiveMode, Watcher};
use trame::{Compiled, Diagnostic, Difference, Options, Version};

/// Compiles text into finished diagrams.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write a first source to change, for one kind of diagram: `trame new gantt plan.trame`.
    New { kind: String, source: PathBuf },
    /// Compile sources to SVG, next to each source.
    Build(Build),
    /// Compile again each time a source changes.
    Watch(Build),
    /// Compile the drawing of what changes between two versions of a source, next to the second one.
    Diff(Diff),
    /// Report errors without writing anything.
    Check(Check),
    /// Answer an editor on the standard input and output, with the Language Server Protocol.
    Lsp,
    /// List the icons, those of AWS with `aws`: `trame icons aws gateway`.
    Icons { words: Vec<String> },
    /// Print the composition the compiler chose, as a `grid` block to paste in the source.
    Grid { source: PathBuf },
}

#[derive(Args)]
struct Build {
    #[arg(required = true)]
    sources: Vec<PathBuf>,
    #[command(flatten)]
    output: Output,
    /// Look for a new composition instead of reusing the one of the `.trame.lock` file.
    #[arg(long)]
    recompose: bool,
}

#[derive(Args)]
struct Check {
    #[arg(required = true)]
    sources: Vec<PathBuf>,
    /// Also report the sources whose SVG, next to them, is not the one that `trame build` writes now.
    #[arg(long)]
    up_to_date: bool,
}

#[derive(Args)]
struct Diff {
    before: PathBuf,
    after: PathBuf,
    #[command(flatten)]
    output: Output,
    /// Print the source of the drawing instead of compiling it.
    #[arg(long)]
    source: bool,
}

#[derive(Args)]
struct Output {
    /// Folder for the results, created when it does not exist.
    #[arg(short, long)]
    out: Option<PathBuf>,
    /// Also write a PNG.
    #[arg(long)]
    png: bool,
    /// Pixels per unit in the PNG.
    #[arg(long, default_value_t = 2.0)]
    scale: f32,
    /// `light`, `dark` or a theme file. Wins over the theme of the source.
    #[arg(long)]
    theme: Option<String>,
}

fn main() -> ExitCode {
    let succeeded = match Cli::parse().command {
        Command::New { kind, source } => handle(&source, "", |_| start(&kind, &source)),
        Command::Build(build) => build.run(),
        Command::Watch(build) => watch(&build),
        Command::Diff(diff) => diff.run(),
        Command::Check(check) => each(&check.sources, |path, source| check.check(path, source)),
        Command::Lsp => server::run().inspect_err(|error| eprintln!("error: {error}")).is_ok(),
        Command::Icons { words } => {
            let (aws, search) = match words.split_first() {
                Some((first, rest)) if first == "aws" => (true, rest.join("-")),
                _ => (false, words.join("-")),
            };
            let names = trame::icon_names(aws, &search);
            names.iter().for_each(|name| println!("{name}"));
            if names.is_empty() {
                eprintln!("no icon is called `{search}`");
            }
            !names.is_empty()
        }
        Command::Grid { source } => {
            let options = Options { theme: None, lock: read_lock(&source) };
            report(&source, |text| trame::grid(text, &options).map(|grid| print!("{grid}")))
        }
    };
    if succeeded { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// Writes a first source, and never over another one.
fn start(kind: &str, path: &Path) -> trame::Result<()> {
    let source = trame::starter(kind)?;
    if path.exists() {
        return Err(Diagnostic::new(format!("{} exists already", path.display())).help("choose another name"));
    }
    write(path, format!("{source}\n").as_bytes())
}

impl Build {
    fn run(&self) -> bool {
        each(&self.sources, |path, source| self.compile(path, source))
    }

    fn compile(&self, path: &Path, source: &str) -> trame::Result<()> {
        let lock = if self.recompose { None } else { read_lock(path) };
        let lock = self.output.compile(path, source, lock)?;
        lock.map_or(Ok(()), |lock| write(&lock_path(path), lock.as_bytes()))
    }
}

impl Check {
    fn check(&self, path: &Path, source: &str) -> trame::Result<()> {
        let compiled = compile(path, source, folder(path), &Options { theme: None, lock: read_lock(path) })?;
        if !self.up_to_date {
            return Ok(());
        }
        let drawing = path.with_extension("svg");
        // Git can write the end of the lines as Windows does.
        let committed = std::fs::read_to_string(&drawing).map(|svg| svg.replace("\r\n", "\n"));
        // A new lock means that the committed one belongs to another version of the source.
        if compiled.lock.is_none() && committed.is_ok_and(|svg| svg == compiled.svg) {
            return Ok(());
        }
        let state = if drawing.exists() { "is not up to date" } else { "does not exist" };
        Err(Diagnostic::new(format!("{} {state}", drawing.display()))
            .help(format!("run `trame build {}`, and commit what it writes", path.display())))
    }
}

impl Diff {
    fn run(&self) -> bool {
        let (Some(before), Some(after)) = (read(&self.before), read(&self.after)) else { return false };
        let Difference { source, warnings } = match trame::diff(&before, &after) {
            Ok(Some(difference)) => difference,
            Ok(None) => {
                eprintln!("nothing changes between {} and {}", self.before.display(), self.after.display());
                return true;
            }
            Err((version, error)) => {
                let (path, source) = match version {
                    Version::Before => (&self.before, &before),
                    Version::After => (&self.after, &after),
                };
                eprint!("{}", error.render(&path.display().to_string(), source));
                return false;
            }
        };
        for warning in warnings {
            eprint!("{}", warning.render(&self.before.display().to_string(), &before));
        }
        if self.source {
            print!("{source}");
            return true;
        }
        // `order.diff.svg` for `order.trame`, which has its own drawing.
        let path = self.after.with_extension("diff.trame");
        handle(&path, &source, |source| self.output.compile(&path, source, None).map(drop))
    }
}

impl Output {
    /// Writes the drawing of a source, next to `path` or in the folder that was asked for. Returns its lock.
    fn compile(&self, path: &Path, source: &str, lock: Option<String>) -> trame::Result<Option<String>> {
        // A theme given on the command line is relative to the current folder.
        let base = if self.theme.is_some() { Path::new("") } else { folder(path) };
        let Compiled { svg, lock, .. } = compile(path, source, base, &Options { theme: self.theme.clone(), lock })?;
        let target = match &self.out {
            Some(out) => out.join(path.file_name().unwrap_or_default()),
            None => path.to_owned(),
        };
        if self.png {
            write(&target.with_extension("png"), &trame::to_png(&svg, self.scale)?)?;
        }
        write(&target.with_extension("svg"), svg.as_bytes())?;
        Ok(lock)
    }
}

/// Compiles a source and prints its warnings.
fn compile(path: &Path, source: &str, base: &Path, options: &Options) -> trame::Result<Compiled> {
    let compiled = trame::compile(source, base, options)?;
    for warning in &compiled.warnings {
        eprint!("{}", warning.render(&path.display().to_string(), source));
    }
    Ok(compiled)
}

/// `diagram.trame.lock`, next to `diagram.trame`.
fn lock_path(source: &Path) -> PathBuf {
    let mut path = source.as_os_str().to_owned();
    path.push(".lock");
    path.into()
}

fn read_lock(source: &Path) -> Option<String> {
    std::fs::read_to_string(lock_path(source)).ok()
}

fn folder(path: &Path) -> &Path {
    path.parent().unwrap_or(Path::new(""))
}

fn write(path: &Path, bytes: &[u8]) -> trame::Result<()> {
    let folder = folder(path);
    let is_ready = if folder.as_os_str().is_empty() { Ok(()) } else { std::fs::create_dir_all(folder) };
    is_ready
        .and_then(|()| std::fs::write(path, bytes))
        .map_err(|error| Diagnostic::new(format!("cannot write {}: {error}", path.display())))?;
    println!("{}", path.display());
    Ok(())
}

/// Handles every source, even after a failure. Tells whether all of them succeeded.
fn each(sources: &[PathBuf], action: impl Fn(&Path, &str) -> trame::Result<()>) -> bool {
    sources.iter().filter(|path| !report(path, |source| action(path, source))).count() == 0
}

/// Reads a source, hands it over, and prints the diagnostic if there is one.
fn report(path: &Path, action: impl FnOnce(&str) -> trame::Result<()>) -> bool {
    read(path).is_some_and(|source| handle(path, &source, action))
}

fn read(path: &Path) -> Option<String> {
    let source = std::fs::read_to_string(path);
    source.map_err(|error| eprintln!("error: cannot read {}: {error}", path.display())).ok()
}

fn handle(path: &Path, source: &str, action: impl FnOnce(&str) -> trame::Result<()>) -> bool {
    let result = action(source);
    if let Err(diagnostic) = &result {
        eprint!("{}", diagnostic.render(&path.display().to_string(), source));
    }
    result.is_ok()
}

fn watch(build: &Build) -> bool {
    let (sender, events) = mpsc::channel();
    let watched = notify::recommended_watcher(sender).and_then(|mut watcher| {
        for path in &build.sources {
            // Editors replace the file when they save, so the folder is what must be watched.
            let folder = if folder(path).as_os_str().is_empty() { Path::new(".") } else { folder(path) };
            watcher.watch(folder, RecursiveMode::NonRecursive)?;
        }
        Ok(watcher)
    });
    let _watcher = match watched {
        Ok(watcher) => watcher,
        Err(error) => {
            eprintln!("error: cannot watch the sources: {error}");
            return false;
        }
    };
    let is_source = |event: notify::Event| {
        !event.kind.is_access()
            && event.paths.iter().any(|p| build.sources.iter().any(|s| s.file_name() == p.file_name()))
    };
    // What is saved from now on is not lost, even during this first build.
    build.run();
    while let Ok(event) = events.recv() {
        if event.is_ok_and(is_source) {
            // One save sends several events: one build answers all those of the next moment.
            std::thread::sleep(Duration::from_millis(60));
            events.try_iter().for_each(drop);
            build.run();
        }
    }
    true
}
