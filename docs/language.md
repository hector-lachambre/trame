# Language

A source starts with the kind of the diagram and its title. Every line that follows is a statement, and all of them have the same
form:

```
type name "Title" [options] { what it holds }
```

```
architecture "Order processing" [subtitle: "From the shop to the carrier", legend-dashed: "Asynchronous"]

person web "Web shop" [description: "Next.js"]

group platform "Commerce platform" {
  service api "Order API" [highlight, description: "validates and prices"]
  store orders [description: "PostgreSQL"]
  queue events
}

web -> api     "POST /orders"
api -> orders  "writes"
api ..> events
```

- **Name:** what the links refer to, in lower case, with hyphens between words. It can be used before it is declared.
- **Text:** what the drawing shows. Without it, `order-events` reads `Order events` and `api-key` reads `API key`.
- **Options:** between brackets, in any order, separated by commas or by new lines. Some stand alone (`highlight`), the others have
  a value (`icon: browser`, `description: "…"`).
- **Braces:** what the statement holds, for a group, a table, a section, an element of a tree or an idea. A short block fits on
  one line, where the word that opens its first statement also opens the next ones: `{ service api  service worker }`. After a
  `}`, any statement can follow: `{ node b { node c }  node d }`.

| Statement | Meaning |
|---|---|
| `service api "Order API"` | An element. Its type comes from the [kind](../README.md#kinds-of-diagrams) of the diagram |
| `group shop "Commerce platform" { … }` | A frame around elements, can be nested |
| `a -> b "Label"` | A link. `..>` is dashed, `<->` and `<..>` go both ways |
| `a, b -> c, d` | One link from each source to each target |
| `a -> b -> c` | A chain, the same as `a -> b` and `b -> c`. The links that have a label are written one by one |
| `grid { … }` | An imposed composition, see below |

| Option of an element | Meaning |
|---|---|
| `description: "…"` | A second line, smaller |
| `icon: browser` | An [icon](#icons). `none` removes the usual one |
| `highlight` | The one element the reader should see first |

| Option of the diagram, on its first line | Meaning |
|---|---|
| `subtitle: "…"` | A line under the title |
| `language: fr` | The language of the words that the drawing adds: dates, headers and legends. `en` by default |
| `theme: dark`, `theme: "path.toml"` | The colours, `light` by default |
| `links: curved` | Curves instead of right angles |
| `direction: down`, `direction: right` | The way a [tree](kinds/tree.md) is read, chosen by the compiler without it |
| `legend-dashed: "…"`, `legend-highlight: "…"` | What the dashed links or the highlight mean |
| `start: 2027-03-01` | The first day of a [Gantt chart](kinds/gantt.md) |
| `unit: "k€"` | The unit of the quantities, in a [Sankey diagram](kinds/sankey.md) |
| `numbered` | A number on each step, link or layer, see [Numbers](#numbers) |
| `delta` | Two versions in one drawing, see [Two versions](versions.md) |

The compiler refuses an option that a statement does not have, and tells which ones it has. A `#` starts a comment.

## Icons

`icon: browser` takes an icon of the built-in line set, `icon: aws/lambda` one of the 765 icons of AWS, in every kind of diagram.
`trame icons` lists the first ones, and `trame icons aws gateway` searches the second ones.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/dark/icons.svg">
  <img src="images/icons.svg" alt="The 48 built-in icons with their names, by theme" width="720">
</picture>

The AWS icons come from the [official package](https://aws.amazon.com/architecture/icons/) of July 2026, converted by
[assets/aws/import.py](../assets/aws/import.py). Their drawing is never changed: a dark background gets the version that AWS made
for it. They stay the property of AWS and are not covered by the licence of the code, see [Licence](../README.md#licence).

## Grid

Without a `grid`, the compiler composes. With one, the author decides which cell each element sits in, as with
`grid-template-areas` in CSS. `.` is an empty cell, and a repeated name stretches the element.

```
grid {
  web  api  orders
  .    api  events
}
```

`trame grid` prints the composition the compiler chose, which is the easiest starting point.

## Numbers

With `numbered` on its first line, a diagram has numbers that a page can refer to: "at step 3, …".

![Uploading a photo](../examples/photo-upload.svg)

- **`flowchart` and `swimlane`:** the steps are numbered, in the order the links of the source name them. The order of the links is
  therefore the order of the process, whatever the lane each step is declared in. Decisions, events and stores have no number.
- **`architecture`, `aws` and `sequence`:** the links are numbered, in the order of the source. The first ones to reach an element
  follow the reading direction.
- **`layers`:** the layers are numbered from the lowest one, as those of the OSI model.

In a [`delta`](versions.md), what is removed has no number, so the numbers are those of the new version. The other kinds have
no such option.

## Themes

A theme is a TOML file with the keys of [themes/light.toml](../themes/light.toml). A text colour under a contrast of 4.5:1 is refused.
