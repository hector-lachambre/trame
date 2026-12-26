# Contributing

```sh
cargo test --release   # unit tests, language, reference drawings, large diagrams, hundreds of random sources
cargo run -- build examples/*.d6s   # after a deliberate change of the drawing
```

The dark drawings of the README are made from the examples of the same name:

```sh
cargo run -- build examples/order-processing.d6s --theme dark --out docs/images/dark
```

Each kind is a module of [src/kinds/](src/kinds/mod.rs): its language (`Grammar`) and what the engine can do for it (`Traits`).
The rest of the compiler reads both and never asks which kind it draws, which a test checks. To add a kind, write its module,
add it to `ALL`, and give it a page in [docs/kinds/](docs/kinds), with a drawing and a source to copy, a row in the table of the
[README](README.md#kinds-of-diagrams) and its drawing among [the others](docs/kinds/README.md).

Every push to `main` that adds a feature, fixes a bug or breaks something makes a release: once the tests pass, the
[workflow](.github/workflows/ci.yml) reads the [Conventional Commits](https://www.conventionalcommits.org), sets the version, writes
[CHANGELOG.md](CHANGELOG.md) and publishes the binaries. A `docs`, `refactor` or `chore` commit waits for the next one.

The VS Code extension is a thin client: what it says about a source comes from [src/editor.rs](src/editor.rs), which reads the
same grammars, so a new kind has its completions without a change there. `editors/vscode/package.sh linux-x64 target/release/d6s`
packages it.

A built-in icon is a file of [assets/icons/](assets/icons): one stroke of 1.75 on a grid of 24, without a colour. Add its name to
[src/icons.rs](src/icons.rs) and to [docs/images/icons.d6s](docs/images/icons.d6s), then build this sheet in both themes.

The logo is in [assets/brand/](assets/brand). `editors/vscode/icon.png` is its `icon.svg` at 256 pixels, and `editors/vscode/file.svg`
the same mark drawn for 16 pixels, with a wider gap at the crossing.
`social-preview.png` is uploaded by hand in the settings of the GitHub repository.

The visual direction and its reference drawings are in [design/](design/tokens.md). Where they differ, the code is right.
