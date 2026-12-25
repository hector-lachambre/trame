# trame

A deterministic diagram compiler written in Rust: a text file goes in, a finished SVG and PNG come out.

![Data platform](examples/data-platform.svg)

Mermaid and D2 place elements with a single layout algorithm, and the result usually needs a second pass by hand. `trame`
draws many compositions, scores the real drawings and keeps the best one. The same source and the same lock always give the
same bytes.

## Installation

Each [release](https://github.com/hector-lachambre/trame/releases/latest) has a binary for Linux, macOS (Intel and Apple Silicon)
and Windows, with nothing else to install. With a Rust toolchain, the latest sources compile with:

```sh
cargo install --locked --git https://github.com/hector-lachambre/trame
```

## Usage

```sh
trame build diagram.trame --png      # diagram.svg and diagram.png, next to the source
trame watch diagram.trame            # compile again on each save
trame diff v1.trame v2.trame         # draw what changes between two versions, in v2.diff.svg
trame check docs/*.trame             # report errors only, for CI
trame grid diagram.trame             # print the chosen composition as a grid block
```

`--out` sets the output folder, `--scale` the resolution of the PNG, `--theme` the theme.

### VS Code

The extension in [editors/vscode/](editors/vscode/README.md) shows the diagram beside its source while you type, with highlighting,
completion, errors and renaming. Each release has one file per system, with the compiler inside:

```sh
code --install-extension trame-vscode-linux-x64.vsix
```

For another editor, `trame lsp` is a language server on the standard input and output.

### Lock file

The first compilation writes the composition it found in `diagram.trame.lock`, next to the source. Commit it: the next
compilations reuse it, which takes a few milliseconds, and the drawing stays the same on every machine and after an update of
`trame`.

A new title, icon, highlight or theme keeps the composition. A new element, group, link or phase makes the compiler look for another
one, as does `trame build --recompose`. A source with a `grid` needs no lock, and the kinds without a `grid`
never write one.

## Language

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
| `service api "Order API"` | An element. Its type comes from the [kind](#kinds) of the diagram |
| `group shop "Commerce platform" { … }` | A frame around elements, can be nested |
| `a -> b "Label"` | A link. `..>` is dashed, `<->` and `<..>` go both ways |
| `a, b -> c, d` | One link from each source to each target |
| `grid { … }` | An imposed composition, see below |

| Option of an element | Meaning |
|---|---|
| `description: "…"` | A second line, smaller |
| `icon: browser` | An [icon](#icons). `none` removes the usual one |
| `highlight` | The one element the reader should see first |

| Option of the diagram, on its first line | Meaning |
|---|---|
| `subtitle: "…"` | A line under the title |
| `theme: dark`, `theme: "path.toml"` | The colours, `light` by default |
| `links: curved` | Curves instead of right angles |
| `direction: down`, `direction: right` | The way a [tree](#trees) is read, chosen by the compiler without it |
| `legend-dashed: "…"`, `legend-highlight: "…"` | What the dashed links or the highlight mean |
| `unit: "k€"` | The unit of the quantities, in a [Sankey diagram](#sankey-diagrams) |
| `numbered` | A number on each step, link or layer, see [Numbers](#numbers) |
| `delta` | Two versions in one drawing, see [Two versions](#two-versions) |

The compiler refuses an option that a statement does not have, and tells which ones it has. A `#` starts a comment.

### Icons

`icon: browser` takes an icon of the built-in line set, `icon: aws/lambda` one of the 765 icons of AWS, in every kind of diagram.
`trame icons` lists the first ones, and `trame icons aws gateway` searches the second ones.

The AWS icons come from the [official package](https://aws.amazon.com/architecture/icons/) of July 2026, converted by
[assets/aws/import.py](assets/aws/import.py). Their drawing is never changed: a dark background gets the version that AWS made
for it. They stay the property of AWS and are not covered by the licence of the code, see [Licence](#licence).

### Grid

Without a `grid`, the compiler composes. With one, the author decides which cell each element sits in, as with
`grid-template-areas` in CSS. `.` is an empty cell, and a repeated name stretches the element.

```
grid {
  web  api  orders
  .    api  events
}
```

`trame grid` prints the composition the compiler chose, which is the easiest starting point.

### Numbers

With `numbered` on its first line, a diagram has numbers that a page can refer to: "at step 3, …".

![Uploading a photo](examples/photo-upload.svg)

- **`flowchart` and `swimlane`:** the steps are numbered, in the order the links of the source name them. The order of the links is
  therefore the order of the process, whatever the lane each step is declared in. Decisions, events and stores have no number.
- **`architecture`, `aws` and `sequence`:** the links are numbered, in the order of the source.
- **`layers`:** the layers are numbered from the lowest one, as those of the OSI model.

In a [`delta`](#two-versions), what is removed has no number, so the numbers are those of the new version. The other kinds have
no such option.

## Kinds

The kind decides which types of elements exist and how the drawing is composed. Each one
has its example below, and others in [examples/](examples).

| Kind | Elements | Composition |
|---|---|---|
| `architecture` | `service`, `store`, `queue`, `person`, `external` | Groups as bands, wide elements above what they lead to |
| `flowchart` | `step`, `decision`, `event`, `store`, `person`, `external` | A main path that goes down or folds, and never climbs |
| `aws` | `service`, `person`, `external` | The conventions of the AWS architecture diagrams |
| `sequence` | `service`, `store`, `queue`, `person`, `external` | Messages from top to bottom, in the order of the source, with the fragments of UML |
| `entities` | `entity` | Tables near the ones they are related to, with no direction |
| `swimlane` | `step`, `decision`, `event`, `store`, in a `lane` | One lane for each participant of a process, across the page or side by side |
| `states` | `state`, with `start` and `end` in the links | From the initial state to the final one, loops beside their state |
| `timeline` | `event`, `period` | A scale proportional to time, events above it, periods in rows under it |
| `git-graph` | `branch`, `commit` | One line per branch, time from left to right |
| `layers` | `component`, in a `layer` or an `across` | Layers on top of each other, in the order of the source, and one or two beside them all |
| `sankey` | `node`, in a `stage` or not | Bars from left to right, joined by flows as wide as their quantity |
| `tree` | `node`, in another `node` | Each element centred on those it holds, down or to the right, leaves in lists |
| `mindmap` | `idea`, in another `idea` | The subject in the middle, branches of the same height on both sides of it |

### Architecture diagrams

Services, stores and queues, what they send to each other, and the groups they belong to.

![Order processing](examples/order-processing.svg)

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

### Flowcharts

Steps and decisions, from one event to another.

![Life of a support ticket](examples/ticket.svg)

```
flowchart "Life of a support ticket"

event opened
step triage [description: "priority and owner", icon: mail]
decision known "Known problem?"
step article "Send the article" [icon: file]
step investigate [highlight, description: "logs, traces, reproduction", icon: function]
decision fixable "Fix needed?"
step fix "Ship a fix" [icon: pipeline]
event closed

opened      -> triage
triage      -> known
known       -> article     "yes"
known       -> investigate "no"
investigate -> fixable
fixable     -> fix         "yes"
fixable     -> closed      "no"
fix         -> closed
article     -> closed
```

### AWS diagrams

In an `aws` diagram each service is its official icon with its name underneath, and the groups have their official frames:
`cloud`, `account`, `region`, `zone`, `vpc`, `public-subnet`, `private-subnet`, `security-group`, `auto-scaling-group`,
`instance`, `data-center`, `server`, plus `group` for anything else.

![Three-tier web application](examples/three-tier-web-application.svg)

The source is in [three-tier-web-application.trame](examples/three-tier-web-application.trame). A smaller one:

```
aws "Orders API"

person client [icon: aws/mobile-client]

region paris "Region eu-west-3" {
  service api "API Gateway" [icon: aws/api-gateway]
  service orders "DynamoDB" [icon: aws/dynamodb]
}

client -> api     "HTTPS"
api    -> orders
```

### Sequence diagrams

The messages appear in the order of the source, and the participants in the order they are declared.

![Password reset](examples/password-reset.svg)

```
sequence "Password reset"

person user "Account holder"
service app "Web application"
service accounts "Account service"
queue mail "Mail queue"

user -> app "ask for a new password"
app -> accounts "find the account"
opt "the account exists" {
  accounts -> accounts "create a one-time token"
  accounts ->> mail "queue the message"
}
accounts ..> app "accepted"
app ..> user "check your mailbox"

section "Opening the link" {
  user -> app "open the link"
  app -> accounts "verify the token"
  alt "the token is valid" {
    accounts ..> app "valid"
    app ..> user "choose a password"
  } else "it is more than 15 minutes old" {
    accounts ..> app "expired"
    app ..> user "ask for a new link"
  }
}
```

`->` is a call, `..>` its reply, and `->>` an asynchronous message, whose sender does not wait. A reply that answers no call is
reported as a warning.

`alt`, `opt` and `loop` are the combined fragments of UML, with their condition. They can be nested. `else` starts the next
case of an `alt`, and its condition is optional. `section` holds a part of the exchange, under its title.

### Data models

An `entities` diagram shows tables, or only the names of the entities for a conceptual model.

![Online store](examples/online-store.svg)

```
entities "Online store"

entity customer {
  id     uuid  [key]
  email  text  [unique]
}

entity order {
  id           uuid         [key]
  customer_id  uuid         [ref: customer, label: "places"]
  paid_at      timestamptz  [null]
}

entity supplier

supplier 1..* -- * order "ships"
```

The full source of the drawing is in [online-store.trame](examples/online-store.trame).

Each line of an entity is a field: its name, its type, then its options among `key`, `unique` and `null`. A type of several words
goes between quotes: `"double precision"`.

`ref: customer` makes the field a foreign key and draws the relation, with an optional `label`. Its cardinalities come from the field: several orders for
one customer, at most one when the field is `unique` or the only key, and `null` makes the customer optional.

A relation can also be written on its own, with `1`, `0..1`, `*` or `1..*` on each side. The ends are drawn in crow's foot
notation.

The label reads from the referenced entity to the one that holds the key ("customer places order"), or from left to right when
the relation is written on its own. Where the drawing makes it read upward or leftward, a triangle shows the direction, as in
UML.

### Swimlanes

A `swimlane` diagram shows a process that goes through several people, teams or systems, with one lane for each.

![Recruitment](examples/recruitment.svg)

```
swimlane "Expense claim"

lane employee {
  step submit "Submit the claim"
  step correct "Correct the claim"
}

lane manager {
  decision approve "Within budget?" [highlight]
}

lane finance "Finance team" [icon: file] {
  step pay "Pay the claim"
  event paid "Claim paid"
}

submit -> approve
approve -> pay "yes"
approve -> correct "no"
correct -> approve
pay -> paid
```

The elements are those of a flowchart: `step`, `decision`, `event` and `store`. Each one stands in the lane of the one who does
it, between the braces. A lane may have an `icon`. The lanes are drawn in the order of the source.

Links join two elements, in one direction. `..>` draws a dashed one, explained by `legend-dashed`.

A process reads from left to right, and its lanes lie one above the other. When it is too long for the width of a page, the
compiler places the lanes side by side and the process reads downward. In a `grid`, give each lane its own rows for the first
layout, or its own columns for the second one.

A `phase` names a part of the process, across the lanes:

![Opening bike stations](examples/bike-stations.svg)

```
phase "Once per city" { permit account map }
phase "For each station" { power solar install register open }
```

It holds the names of its elements, separated by spaces, on one line or on several, and is written outside of the lanes. The phases follow each
other in the order of the source and never share a step of the process, in a `grid` neither. An element can belong to no phase:
it then stands outside of them all.

### State machines

A `states` diagram shows the life of one object: its states, and what makes it go from one to another.

![Order lifecycle](examples/order-lifecycle.svg)

```
states "Order lifecycle"

state draft [description: "the customer edits it"]
state submitted
state paid [highlight]
state cancelled

start -> draft
draft -> submitted "submit [cart not empty]"
draft -> draft "add an item"
submitted -> paid "payment received / send the receipt"
submitted -> cancelled "cancel"
paid -> end
cancelled -> end
```

`state` is the only element. `start` and `end` are used in transitions without being declared: `start` leads to one state, and
any number of states lead to `end`. Up to three transitions share the same final disc, beyond that each one has its own.

A label follows the UML form `event [guard] / action`. It is free text: a long one takes several lines, broken before its guard
or its action when possible. A transition from a state to itself is drawn as a loop and needs a label.

`group` makes a composite state. `start` and `end` written between its braces are its own, and transitions can leave from the
group itself or lead to it:

```
group payment "Payment" {
  state ready
  state sent

  start -> ready
  ready -> sent "daily batch"
  sent -> end "transfer executed"
}

submitted -> payment "approve"
payment -> cancelled "cancel"
```

A transition is always written `->`: dashed links and links that go both ways mean nothing here.

### Timelines

A `timeline` diagram shows what happened or what is planned: a roadmap, an incident report, the history of a project.

![Checkout incident of 12 May](examples/checkout-incident.svg)

```
timeline "Migration to the new platform"

period 2026-01..2026-03 "Design" [description: "target architecture"]
period 2026-03..2026-08 "Build"
event 2026-02-12 "Architecture review"
event 2026-09-05 "Production cutover" [highlight, description: "4 hours of downtime"]

section "Second phase" {
  period 2026-10..2027-01 "Decommission the old platform"
}
```

An `event` has one date, a `period` has two, joined by `..`. The dates stand where other elements have a name, since no link refers
to an entry. The text and the options come next, as elsewhere.

A date is as precise as what the author knows: `2026`, `2026-03`, `2026-03-15` or `2026-03-15T14:30`, and all of them can be mixed.
When everything happens in one day, `14:30` alone is enough, in the whole source. A period includes its last day, month or year:
`2026-01..2026-03` ends with March. An event known to the month stands in the middle of that month.

A period is drawn as a bar with its text underneath, so that a short one reads as well as a long one.

`section "…" { … }` gathers entries in rows of their own, beside their title and on the same scale.

The scale is always proportional to time, and its graduations, from one minute to a thousand years, follow the span. When everything
that matters fits in a corner of it, the empty stretch that takes most of the room is cut: the line is open there, with the length
of what is left out, and the scale is the same on both sides.

The dates decide where everything goes: a timeline has no links, no groups and no `grid`.

### Git graphs

A `git-graph` shows a branching strategy, or the real history of a change.

![GitFlow release cycle](examples/gitflow.svg)

```
git-graph "Release with a hotfix"

branch main [highlight]
commit main "Initial release" [tag: "1.0.0"]
branch develop [from: main]
commit develop "Add the search"
branch hotfix "hotfix/login" [from: main]
commit hotfix "Fix the login"
hotfix -> main [tag: "1.0.1"]
hotfix -> develop
develop -> main "Release" [tag: "1.1.0"]
```

| Statement | Meaning |
|---|---|
| `branch main` | The first branch |
| `branch develop [from: main]` | A branch that leaves the last commit of another one |
| `commit develop "Message" [tag: "1.0.0"]` | A commit. The message and the tag are optional |
| `develop -> main "Message" [tag: "1.1.0"]` | A merge commit, drawn as a hollow dot |

The order of the lines is the order of time. There is no current branch: each statement names its own. A branch shows its name
as it is written, and a text gives the real one when it holds other characters: `branch search "feature/search" [from: main]`.

The compiler refuses a history that git could not hold, or that the drawing could not tell: a merge that brings nothing new, a
tag given twice, a branch without a commit, or a branch that leaves another one before its first commit.

The first branch stays at the top, and the others are ordered to avoid crossings. A git graph has no `grid` and needs no lock
file. Up to 30 commits, its texts stay readable on a page of 1200 pixels, as long as the names of the branches are short.

### Layers

A `layers` diagram shows what a system stands on: each layer uses the one under it.

![Application platform](examples/application-platform.svg)

```
layers "Application platform"

layer applications {
  component shop "Web shop" [icon: shop]
  component office "Back office" [icon: dashboard]
}

layer shared "Shared services" [highlight, description: "One team, one contract"] {
  component identity [icon: person]
  component payments [icon: card]
  component search [icon: search]
}

layer runtime { component kubernetes  component mesh "Service mesh" }

layer system "Operating system"

across observability { component metrics  component logs  component traces }
```

| Statement | Meaning |
|---|---|
| `layer runtime "Runtime" { … }` | A layer, from the top one to the lowest one. Without components, its name takes the whole width |
| `component search "Search"` | What a layer is made of, from left to right |
| `across security "Security" { … }` | What concerns every layer: it stands beside them, over their whole height |

A layer and an `across` take a `description` and a `highlight`, a component takes an `icon` too. The icons of a layer are drawn when
each of its components has one.

The components share the width of their layer, so two layers with as many components have the same columns. A row holds up to six of
them, and a longer list takes several rows of close lengths. Up to two `across` stand on the right, in the order of the source.

With `numbered`, each layer gets its number, from the lowest one:

![The seven layers of the OSI model](examples/network-model.svg)

The order of the source decides where everything goes: a stack has no links, no groups and no `grid`.
Another example has wrapped rows and two `across`: [meter-firmware](examples/meter-firmware.svg).

### Sankey diagrams

A `sankey` diagram shows where a quantity comes from and where it goes: a budget, an energy balance, the visits of a site.

![Monthly cloud costs](examples/cloud-costs.svg)

```
sankey "Monthly cloud costs" [subtitle: "In thousands of euros"]

stage teams "Teams" {
  node product
  node data
}

stage services "Services" {
  node compute [highlight]
  node storage
}

product -> compute  46
data    -> compute  12.5
data    -> storage  16
```

| Statement | Meaning |
|---|---|
| `node compute "Compute"` | A bar, as high as what goes through it. `highlight` colours its flows too |
| `stage services "Services" { … }` | A column of nodes, under its title. The columns follow the order of the source |
| `product -> compute 46` | A flow and its quantity, a number above zero such as `46` or `12.5` |

A flow goes to a later stage, and can skip some. It has one source, one target and no text, and two nodes have one flow between
them at most.

The stages are optional, but they hold every node or none. [Without them](examples/household-waste.svg), each node stands after
the last one that leads to it.

Each node shows its total, which the compiler adds up without rounding. `unit: "k€"` on the first line writes a unit after it.
When a node receives more than it sends, or the opposite, its bar takes the larger of the two and a warning gives the
difference. A first or a last node only has one side, so it never gets this warning.

The compiler orders the nodes and their flows to avoid the crossings, the widest first, then keeps the flows as level as it can.
The order of the lines does not impose anything, there is no `grid`, and no lock file is needed.

All the heights of a drawing share one scale. A flow too small for it is drawn one pixel high, with a warning. A quantity that comes
back to where it started is an error: a second node shows its return.

### Trees

A `tree` shows a hierarchy where each element has one parent: an organisation, the breakdown of a cost or of a project, the
folders of a repository.

![Engineering organisation](examples/engineering-organisation.svg)

```
tree "Storefront team"

node clara "Clara Bennett" [description: "Head of the storefront", highlight] {
  node felix "Felix Morgan" [description: "Web lead"] {
    node nora "Nora Walsh" [description: "Frontend engineer"]
    node leo "Leo Martin" [description: "Accessibility engineer"]
  }
  node nadia "Nadia Chen" [description: "Payments lead"] {
    node jon "Jon Bell" [description: "Backend engineer"]
  }
}
```

An element holds others between its braces, at any depth, so there is no link to write and no `grid`. A tree has one root, and the
children keep the order of the source. An element that holds others is a box, and a leaf is a text.

`direction` is `down` or `right`. Without it, a tree goes down up to three levels and to the right from four, unless the page would
be wider than 1600 pixels, wider than 2.25 times its height or higher than wide, and the other direction does better. When the tree
goes down, the leaves of an element hang from it in a list, on one side or on both, in as many lists as the proportions of the page
ask for.

When the tree goes to the right, a leaf whose description is a quantity, as in `description: "780 kB"`, has it on the line of its
name, and the quantities of a level share a column:

![What a web page weighs](examples/page-weight.svg)

[Opening a second warehouse](examples/warehouse-opening.svg) has five levels and branches of very different sizes.

### Mind maps

A `mindmap` shows the ideas around one subject: the preparation of an event, the scope of a project, the revision of a course.

![Launch of a mobile application](examples/product-launch.svg)

```
mindmap "Photosynthesis" [subtitle: "Biology, first year"]

idea inputs {
  idea light { idea pigments }
  idea water "Water from the soil"
  idea carbon-dioxide "Carbon dioxide from the air"
}
idea products {
  idea oxygen "Oxygen from water"
  idea carbohydrates { idea starch  idea sucrose  idea cellulose }
}
idea calvin-cycle "Calvin cycle" {
  idea fixation "Carbon fixation" [description: "Catalysed by Rubisco"]
  idea reduction [highlight]
}
```

The title of the diagram is the subject, and `subtitle` goes under it, in the same shape. An idea holds others between its braces, at
any depth, so there is no link to write and no `grid`. Its `description` is a short explanation under its text. Without a
`highlight`, the subject itself stands out.

The compiler cuts the list of main branches in two parts of the same height: the first ones are on the left from top to bottom, the
next ones on the right. A main branch is never divided, so a very large one is better written as several. The page is at most 1584
pixels wide, with shorter lines when that is enough, and grows beyond when the texts cannot be cut further.

[Photosynthesis](examples/photosynthesis.svg) has four levels and explanations, and [Moving house](examples/moving-house.svg) eight
main branches.

## Two versions

With `delta` on its first line, a diagram shows two versions in one drawing: what is added, removed and changed, and what stays.
Every kind has it, except `timeline`, `git-graph`, `sankey` and `mindmap`.

![Checkout migration to events](examples/checkout-migration.svg)

```
architecture "Order service split" [delta, subtitle: "The shop backend gives way to a dedicated service"]

service shop "Web shop"
service monolith "Shop backend" [removed]
service orders "Order API" [added]
store database [changed, description: "PostgreSQL 14 to 17"]

shop     -> monolith "REST" [removed]
shop     -> orders   "REST" [added]
monolith -> database "writes" [removed]
orders   -> database "writes" [added]
```

Elements, groups and links get one more option: `added`, `removed` or `changed`. Without any of them, they stay the same.

- A link to a removed element is `removed`, a link to an added one is `added`. The option is always written, and a mismatch is an
  error, as is a link between an added element and a removed one.
- What a removed group holds is removed too. An element that leaves the group and stays is declared where it stands in the new
  version. An added group can hold elements that were already there.
- To replace an element, declare both versions under two names. They are placed next to each other when they share a link.
- The compiler draws the legend of the changes in use. `legend-dashed` and `legend-highlight` add to it, and a highlighted element
  keeps the sign of its change.
- A diagram where nothing changes is an error. A `changed` element without a description, or a `changed` link without a label, is a
  warning: say what changes, as in `"SOAP to REST"`.

In a data model, the fields change too, and the relation of a `ref` follows its field:

![Online store, version 2](examples/online-store-change.svg)

```
entity order {
  id          uuid                  [key]
  address_id  uuid                  [added, ref: address, label: "ships to"]
  total       "integer to numeric"  [changed]
  paid_at     timestamp             [null, removed]
}
```

A field whose `ref` points to another entity is written twice under the same name, `removed` then `added`.

The other kinds have an example too: [flowchart](examples/release-process-change.svg), [swimlane](examples/expense-claim-change.svg),
[states](examples/order-lifecycle-change.svg), [aws](examples/order-pipeline-change.svg),
[sequence](examples/sign-in-change.svg), [layers](examples/hosting-change.svg) and
[tree](examples/engineering-organisation-change.svg). In a tree, what a removed element holds is removed too, as in a group.

Changing only these options keeps the composition of the lock file.

## Comparing two sources

`trame diff` writes these options itself, from the two versions of a source:

```sh
git show main:order.trame > /tmp/order.trame
trame diff /tmp/order.trame order.trame --png      # order.diff.svg and order.diff.png, next to order.trame
trame diff /tmp/order.trame order.trame --source   # print the source of the drawing instead
```

It takes `--out`, `--scale` and `--theme` like `build`, and writes no lock file. The printed source is an ordinary one, to edit or to
commit.

Elements, groups and fields are the same when they have the same name, so a new name is a removal and an addition. Links are the
same when they join the same ends with the same arrow. The title, the theme and the highlight are those of the new version, and a
`grid` is left out.

- A new title, type, icon or description, or a move to another group, makes an element `changed`. Its description says how:
  `PostgreSQL 14 to 17`, `was Billing`, `moved from Finance`. A text of more than three words is only given in its new version.
  A group and a table have no description, so they only get the sign, with both titles when it changes.
- A layer that moves among the others is `changed`: `was above Runtime`.
- A link is `changed` when its label is. A field is `changed` with its type or its options, and replaced when its `ref` points to
  another entity.
- Messages are compared in their order. One that moves, into an `alt` for example, is removed from its place and added to the new one.
- A warning tells what the drawing cannot show: a group that went away while its elements stay, or a removed link that the new
  version cannot hold, such as one between a group and an element that has joined it.

When nothing changes, the command says so, writes nothing and succeeds. The order of the statements is not a change, except for
messages and layers, nor is a comment, a highlight or a `grid`.

## Spacing

Distance says what belongs together. The compiler deduces families from the links (parallel branches, an element that only
serves another one, siblings, steps of a chain) and sizes each gap from them: 40 between siblings, 112 between strangers. Each
level of nested groups also has more air than the groups it holds, inside and around its frame.

## How it works

1. **Composition** (`graph/place.rs`, `graph/profile.rs`): simulated annealing from fixed seeds explores hundreds of thousands
   of placements against an estimate of the final quality, with the weights of the kind of diagram.
2. **Routing** (`graph/route.rs`): each link takes the cheapest path through the lanes between cells. Nothing has a size yet.
3. **Dimensions** (`graph/layout.rs`, `graph/families.rs`, `graph/labels.rs`): gaps follow the families, lanes get the room
   their links need, and grow until every label fits.
4. **Choice** (`graph/mod.rs`): the drawings are scored on crossings, bends, parallel links, links through foreign groups,
   length, proportions, width and empty areas. The best ones are then modified and drawn again, as long as the score improves.
5. **Relaxation** (`graph/relax.rs`): curved links become elastic ropes, pushed away by elements and by each other.
6. **Audit** (`graph/audit.rs`): a drawing where a link runs over an element, or where a label touches anything, is refused.

Steps 1 and 2 to 4 use every core. The results are compared in a fixed order, so the number of cores changes nothing.

Text is measured with the embedded Inter fonts, which are also written in the SVG. A glyph they lack is an error.

## Themes

A theme is a TOML file with the keys of [themes/light.toml](themes/light.toml). A text colour under a contrast of 4.5:1 is refused.

## Limits

- Outside sequences, data models and state machines, an element has no link to itself.
- Up to about 17 elements, the texts stay readable on a page of 1200 pixels. With 28, the page has to be 1600 pixels wide, or
  the diagram split in two.
- The first compilation of a small diagram takes less than a second, one of 28 elements about 12 seconds. With its lock
  file, any of them takes less than 50 milliseconds.

## Development

```sh
cargo test --release   # unit tests, language, reference drawings, large diagrams, hundreds of random sources
cargo run -- build examples/*.trame   # after a deliberate change of the drawing
```

Each kind is a module of [src/kinds/](src/kinds/mod.rs): its language (`Grammar`) and what the engine can do for it (`Traits`).
The rest of the compiler reads both and never asks which kind it draws, which a test checks. To add a kind, write its module,
add it to `ALL`, and give it an example here.

Every push to `main` that adds a feature, fixes a bug or breaks something makes a release: once the tests pass, the
[workflow](.github/workflows/ci.yml) reads the [Conventional Commits](https://www.conventionalcommits.org), sets the version, writes
[CHANGELOG.md](CHANGELOG.md) and publishes the binaries. A `docs`, `refactor` or `chore` commit waits for the next one.

The VS Code extension is a thin client: what it says about a source comes from [src/editor.rs](src/editor.rs), which reads the
same grammars, so a new kind has its completions without a change there. `editors/vscode/package.sh linux-x64 target/release/trame`
packages it.

The visual direction and its reference drawings are in [design/](design/tokens.md). Where they differ, the code is right.

## Licence

The code is under the [Apache License 2.0](LICENSE). The AWS Architecture Icons and the Inter fonts are not covered by it:
the icons belong to Amazon Web Services and are published under [CC BY-ND 2.0](assets/aws/LICENSE), the fonts are under the
[SIL Open Font License](assets/fonts/OFL.txt). Details are in [NOTICE](NOTICE).
