<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-dark.svg">
    <img src="assets/brand/logo-light.svg" alt="d6s" height="88">
  </picture>
</h1>

A deterministic compiler that turns a text file into a finished diagram, in SVG and PNG.
The name is short for *diagrams*: d, six letters, s.

[![CI](https://github.com/hector-lachambre/d6s/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/hector-lachambre/d6s/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/hector-lachambre/d6s?color=244EDD)](https://github.com/hector-lachambre/d6s/releases/latest)

<p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/dark/order-processing.svg">
    <img src="examples/order-processing.svg" alt="Order processing: the services of a commerce platform and the messages between them">
  </picture>
</p>

Mermaid and D2 place elements with a single layout algorithm, and the result usually needs a second pass by hand. `d6s`
draws many compositions, scores the real drawings and keeps the best one. A lock file keeps that composition, on every
machine and after an update.

<details>
<summary>Source of this diagram</summary>

```
architecture "Order processing" [legend-dashed: "Asynchronous"]

person web "Web shop" [description: "Next.js"]

group platform "Commerce platform" {
  service gateway "API gateway" [description: "TLS, rate limits", icon: gateway]
  service order "Order service" [highlight, description: "validates and prices"]
  store orders [description: "PostgreSQL"]
  queue events "Order events" [description: "Kafka topic"]
  service billing [description: "invoices and refunds"]
  service shipping [description: "labels and tracking"]
}

external stripe [description: "card payments"]
external carrier "Carrier API"

web      ->  gateway           "HTTPS"
gateway  ->  order             "POST /orders"
order    ->  orders            "writes"
order    ..> events            "order.created"
events   ..> billing, shipping
billing  ->  stripe            "charge"
shipping ->  carrier           "book pickup"
```

</details>

## Installation

Each [release](https://github.com/hector-lachambre/d6s/releases/latest) has a binary for Linux, macOS and Windows, with nothing
else to install. On Linux:

```sh
releases=https://github.com/hector-lachambre/d6s/releases/latest/download
curl -L $releases/d6s-x86_64-unknown-linux-gnu.tar.gz | tar xz
sudo install d6s-x86_64-unknown-linux-gnu/d6s /usr/local/bin/
```

The other archives are `aarch64-unknown-linux-gnu`, `aarch64-apple-darwin` (Apple Silicon), `x86_64-apple-darwin` and
`x86_64-pc-windows-msvc`. With a Rust toolchain, the latest sources compile with:

```sh
cargo install --locked --git https://github.com/hector-lachambre/d6s
```

## First diagram

Write this in `photo-sharing.d6s`:

```
architecture "Photo sharing"

person visitor
service app "Web application"
store accounts [description: "PostgreSQL"]
store photos [description: "object storage"]

visitor -> app "HTTPS"
app -> accounts "signs in"
app -> photos "uploads"
```

Then compile it:

```sh
d6s build photo-sharing.d6s --png
```

The compiler writes `photo-sharing.svg` and `photo-sharing.png` next to the source:

<p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/dark/photo-sharing.svg">
    <img src="examples/photo-sharing.svg" alt="Photo sharing: a visitor, a web application and its two stores" width="560">
  </picture>
</p>

It also writes `photo-sharing.d6s.lock`, which holds the composition. Commit it with the source.

## Kinds of diagrams

The first word of a source is the kind of its diagram. Each page has a drawing and a source to copy, and
[one page](docs/kinds/README.md) shows a drawing of every kind. `d6s new gantt plan.d6s` writes the
source of a page in a file of your own, ready to change.

| Kind | Shows |
|---|---|
| [`architecture`](docs/kinds/architecture.md) | Services, stores and queues, what they send to each other, the groups they belong to |
| [`flowchart`](docs/kinds/flowchart.md) | Steps and decisions, from one event to another |
| [`aws`](docs/kinds/aws.md) | An AWS architecture, with the official icons and frames |
| [`sequence`](docs/kinds/sequence.md) | Messages between participants, with the fragments of UML |
| [`entities`](docs/kinds/entities.md) | A data model, its tables and their relations in crow's foot notation |
| [`swimlane`](docs/kinds/swimlane.md) | A process, with one lane for each participant |
| [`states`](docs/kinds/states.md) | The life of an object, from state to state |
| [`timeline`](docs/kinds/timeline.md) | Events and periods, on a scale proportional to time |
| [`gantt`](docs/kinds/gantt.md) | The schedule of a project, with its dates, its critical path and its slack |
| [`git-graph`](docs/kinds/git-graph.md) | Branches, commits and merges |
| [`layers`](docs/kinds/layers.md) | What a system stands on, one layer above the other |
| [`sankey`](docs/kinds/sankey.md) | Where a quantity comes from and where it goes |
| [`tree`](docs/kinds/tree.md) | A hierarchy where each element has one parent |
| [`mindmap`](docs/kinds/mindmap.md) | The ideas around one subject |
| [`quadrant`](docs/kinds/quadrant.md) | Items on two axes, such as effort and value |
| [`classes`](docs/kinds/classes.md) | The classes of a program, their members, inheritance and relations |

<table>
  <tr>
    <td width="50%">
      <a href="docs/kinds/aws.md">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/images/dark/three-tier-web-application.svg">
          <img src="examples/three-tier-web-application.svg" alt="AWS diagram of a three-tier web application">
        </picture>
      </a>
    </td>
    <td width="50%">
      <a href="docs/kinds/entities.md">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/images/dark/online-store.svg">
          <img src="examples/online-store.svg" alt="Data model of an online store">
        </picture>
      </a>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <a href="docs/kinds/timeline.md">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/images/dark/checkout-incident.svg">
          <img src="examples/checkout-incident.svg" alt="Timeline of an incident">
        </picture>
      </a>
    </td>
    <td width="50%">
      <a href="docs/kinds/git-graph.md">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/images/dark/gitflow.svg">
          <img src="examples/gitflow.svg" alt="Git graph of a release cycle">
        </picture>
      </a>
    </td>
  </tr>
</table>

More drawings, with their sources, are in [examples/](examples).

## Commands

```sh
d6s new gantt plan.d6s             # write a first source to change, for this kind of diagram
d6s build diagram.d6s --png        # diagram.svg and diagram.png, next to the source
d6s watch diagram.d6s              # compile again on each save
d6s diff v1.d6s v2.d6s             # draw what changes between two versions, in v2.diff.svg
d6s check docs/*.d6s               # report errors, and write nothing
d6s check --up-to-date docs/*.d6s  # in CI: also report the drawings that have to be built again
d6s grid diagram.d6s               # print the chosen composition as a grid block
d6s icons aws gateway              # search the icons
d6s lsp                            # language server, on the standard input and output
```

`--out` sets the output folder, `--scale` the resolution of the PNG, `--theme` the theme.

The project was called `trame` until version 0.13, and its `.trame` files still compile.

## VS Code

The [extension](editors/vscode/README.md) shows the diagram beside its source while you type, with highlighting, completion,
errors and renaming. It is installed from a file, with the compiler inside:

| System | File |
| --- | --- |
| Linux | [x64](https://github.com/hector-lachambre/d6s/releases/latest/download/d6s-vscode-linux-x64.vsix), [ARM](https://github.com/hector-lachambre/d6s/releases/latest/download/d6s-vscode-linux-arm64.vsix) |
| macOS | [Apple Silicon](https://github.com/hector-lachambre/d6s/releases/latest/download/d6s-vscode-darwin-arm64.vsix), [Intel](https://github.com/hector-lachambre/d6s/releases/latest/download/d6s-vscode-darwin-x64.vsix) |
| Windows | [x64](https://github.com/hector-lachambre/d6s/releases/latest/download/d6s-vscode-win32-x64.vsix) |

In VS Code, run **Extensions: Install from VSIX...** from the command palette and choose the file. On the command line:

```sh
code --install-extension d6s-vscode-linux-x64.vsix
```

An extension installed this way does not update itself: install the file of the new release over it.

## Documentation

- [Language](docs/language.md): statements, options, icons, grid, numbers and themes
- [Two versions in one drawing](docs/versions.md): the `delta` option and `d6s diff`
- [Composition](docs/composition.md): lock file, spacing and steps of the compiler

## Limits

- Outside sequences, data models and state machines, an element has no link to itself.
- Up to about 17 elements, the texts stay readable on a page of 1200 pixels. With 28, the page has to be 1600 pixels wide, or
  the diagram split in two.
- The first compilation of a small diagram takes about a second, one of 28 elements about 12 seconds. With its lock
  file, any of them takes less than 50 milliseconds.

## Contributing

The structure of the code, the tests and the release process are in [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

The code is under the [Apache License 2.0](LICENSE). The AWS Architecture Icons and the Inter fonts are not covered by it:
the icons belong to Amazon Web Services and are published under [CC BY-ND 2.0](assets/aws/LICENSE), the fonts are under the
[SIL Open Font License](assets/fonts/OFL.txt). Details are in [NOTICE](NOTICE).
