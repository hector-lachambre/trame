# trame

A deterministic diagram compiler written in Rust: a text file goes in, a finished SVG and PNG come out.

![Data platform](examples/data-platform.svg)

Mermaid and D2 place elements with a single layout algorithm, and the result usually needs a second pass by hand. `trame`
draws many compositions, scores the real drawings and keeps the best one. The same source and the same lock always give the
same bytes.

## Usage

```sh
cargo install --path .

trame build diagram.trame --png      # diagram.svg and diagram.png, next to the source
trame watch diagram.trame            # compile again on each save
trame check docs/*.trame             # report errors only, for CI
trame grid diagram.trame             # print the chosen composition as a grid block
```

`--out` sets the output folder, `--scale` the resolution of the PNG, `--theme` the theme.

### Lock file

The first compilation writes the composition it found in `diagram.trame.lock`, next to the source. Commit it: the next
compilations reuse it, which takes a few milliseconds, and the drawing stays the same on every machine and after an update of
`trame`.

A new title, icon, highlight or theme keeps the composition. A new element, group or link makes the compiler look for another
one, as does `trame build --recompose`. A source with a `grid` needs no lock, and neither does a sequence, a timeline or a git graph.

## Language

One statement per line. A source starts with the kind of diagram and a title. Names can be used before they are declared,
and the fields of an element come in any order.

```
architecture "Order processing"
subtitle "From the shop to the carrier"
highlight api

person web title "Web shop" description "Next.js"

group platform title "Commerce platform" {
  service api title "Order API" description "validates and prices"
  store orders description "PostgreSQL"
  queue events
}

web -> api     "POST /orders"
api -> orders  "writes"
api ..> events

legend dashed "Asynchronous"
```

| Statement | Meaning |
|---|---|
| `<role> <name> [title "…"] [description "…"] [icon …]` | An element. Without a title, `order-events` reads `Order events`, `api-key` reads `API key` |
| `group <name> [title "…"] {` ... `}` | A frame around elements, can be nested |
| `a -> b ["Label"]` | A link. `..>` is dashed, `<->` and `<..>` go both ways |
| `a -> b, c` | One link to each target |
| `highlight <name>` | The one element the reader should see first |
| `legend dashed "…"`, `legend highlight "…"` | What the dashed links or the highlight mean |
| `subtitle "…"` | A line under the title |
| `links orthogonal`, `links curved` | Right angles (default) or curves |
| `theme light`, `theme dark`, `theme "path.toml"` | The colours |
| `grid {` ... `}` | An imposed composition, see below |
| `section "…"`, `a ->> b`, `alt "…" {` ... `}` | A divider, an asynchronous message and a fragment, in a [sequence](#sequence-diagrams) |
| `entity <name> {` ... `}`, `a 1 -- * b` | A table and a relation, in a [data model](#data-models) |
| `lane <name> [title "…"] [icon …] {` ... `}` | A participant and its steps, in a [swimlane](#swimlanes) |
| `state <name>`, `start -> a`, `a -> end` | A state, the initial one and the final one, in a [state machine](#state-machines) |
| `event <name> <date>`, `period <name> <date> to <date>` | What happens and what lasts, in a [timeline](#timelines) |
| `branch`, `commit`, `merge` | The history of a [git graph](#git-graphs) |

Names are in lower case, with hyphens between words.

### Icons

`icon browser` takes an icon of the built-in line set, `icon aws/lambda` one of the 765 icons of AWS, in every kind of diagram.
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

## Kinds

The kind decides which roles exist and how the drawing is composed. Each one
has its example below, and others in [examples/](examples).

| Kind | Roles | Composition |
|---|---|---|
| `architecture` | `service`, `store`, `queue`, `person`, `external` | Groups as bands, wide elements above what they lead to |
| `architecture-delta` | Those of `architecture` | An architecture and what changes in it, from one version to the next |
| `flowchart` | `step`, `decision`, `event`, `store`, `person`, `external` | A main path that goes down or folds, and never climbs |
| `aws` | `service`, `person`, `external` | The conventions of the AWS architecture diagrams |
| `sequence` | `service`, `store`, `queue`, `person`, `external` | Messages from top to bottom, in the order of the source, with the fragments of UML |
| `entities` | `entity` | Tables near the ones they are related to, with no direction |
| `swimlane` | `step`, `decision`, `event`, `store`, in a `lane` | One lane for each participant of a process, across the page or side by side |
| `states` | `state`, with `start` and `end` in the links | From the initial state to the final one, loops beside their state |
| `timeline` | `event`, `period` | A scale proportional to time, events above it, periods in rows under it |
| `git-graph` | none, it has `branch`, `commit` and `merge` | One line per branch, time from left to right |

### Architecture diagrams

Services, stores and queues, what they send to each other, and the groups they belong to.

![Order processing](examples/order-processing.svg)

```
architecture "Order processing"
highlight order

person web title "Web shop" description "Next.js"

group platform title "Commerce platform" {
  service gateway title "API gateway" description "TLS, rate limits" icon gateway
  service order title "Order service" description "validates and prices"
  store orders description "PostgreSQL"
  queue events title "Order events" description "Kafka topic"
  service billing description "invoices and refunds"
  service shipping description "labels and tracking"
}

external stripe description "card payments"
external carrier title "Carrier API"

web      ->  gateway           "HTTPS"
gateway  ->  order             "POST /orders"
order    ->  orders            "writes"
order    ..> events            "order.created"
events   ..> billing, shipping
billing  ->  stripe            "charge"
shipping ->  carrier           "book pickup"

legend dashed "Asynchronous"
```

### Architecture deltas

An `architecture-delta` diagram shows two versions of an architecture in one drawing: what is added, removed and changed, and what
stays.

![Checkout migration to events](examples/checkout-migration.svg)

```
architecture-delta "Order service split"
subtitle "The shop backend gives way to a dedicated service"

service shop title "Web shop"
service monolith title "Shop backend" removed
service orders title "Order API" added
store database description "PostgreSQL 14 to 17" changed

shop     -> monolith "REST"   removed
shop     -> orders   "REST"   added
monolith -> database "writes" removed
orders   -> database "writes" added
```

It accepts everything `architecture` does, plus one word at the end of an element, a group or a link: `added`, `removed` or
`changed`. Without any of them, it stays the same.

- A link to a removed element is `removed`, a link to an added one is `added`. The word is always written, and a mismatch is an
  error, as is a link between an added element and a removed one.
- What a removed group holds is removed too. An element that leaves the group and stays is declared where it stands in the new
  version. An added group can hold elements that were already there.
- To replace an element, declare both versions under two names. They are placed next to each other when they share a link.
- The compiler draws the legend of the changes in use. `legend dashed` and `legend highlight` add to it, and a highlighted element
  keeps the sign of its change.
- A diagram where nothing changes is an error. A `changed` element without a description, or a `changed` link without a label, is a
  warning: say what changes, as in `"SOAP to REST"`.

Changing only these words keeps the composition of the lock file.

### Flowcharts

Steps and decisions, from one event to another.

![Life of a support ticket](examples/ticket.svg)

```
flowchart "Life of a support ticket"
highlight investigate

event opened
step triage description "priority and owner" icon mail
decision known title "Known problem?"
step article title "Send the article" icon file
step investigate description "logs, traces, reproduction" icon function
decision fixable title "Fix needed?"
step fix title "Ship a fix" icon pipeline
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

person client icon aws/mobile-client

region paris title "Region eu-west-3" {
  service api title "API Gateway" icon aws/api-gateway
  service orders title "DynamoDB" icon aws/dynamodb
}

client -> api     "HTTPS"
api    -> orders
```

### Sequence diagrams

The messages appear in the order of the source, and the participants in the order they are declared.

![Password reset](examples/password-reset.svg)

```
sequence "Password reset"

person user title "Account holder"
service app title "Web application"
service accounts title "Account service"
queue mail title "Mail queue"

user -> app "ask for a new password"
app -> accounts "find the account"
opt "the account exists" {
  accounts -> accounts "create a one-time token"
  accounts ->> mail "queue the message"
}
accounts ..> app "accepted"
app ..> user "check your mailbox"

section "Opening the link"
user -> app "open the link"
app -> accounts "verify the token"
alt "the token is valid" {
  accounts ..> app "valid"
  app ..> user "choose a password"
  else "it is more than 15 minutes old"
  accounts ..> app "expired"
  app ..> user "ask for a new link"
}
```

`->` is a call, `..>` its reply, and `->>` an asynchronous message, whose sender does not wait. A reply that answers no call is
reported as a warning.

`alt`, `opt` and `loop` are the combined fragments of UML, with their condition. They can be nested. `else` starts the next
case of an `alt`, and its condition is optional. `section` separates two parts of the exchange.

### Data models

An `entities` diagram shows tables, or only the names of the entities for a conceptual model.

![Online store](examples/online-store.svg)

```
entities "Online store"

entity customer {
  id     uuid  key
  email  text  unique
}

entity order {
  id           uuid         key
  customer_id  uuid         -> customer "places"
  paid_at      timestamptz  null
}

entity supplier

supplier 1..* -- * order "ships"
```

The full source of the drawing is in [online-store.trame](examples/online-store.trame).

Each line of an entity is a field: its name, its type, then `key`, `unique` or `null`. A type of several words goes between
quotes: `"double precision"`.

`-> customer` makes the field a foreign key and draws the relation. Its cardinalities come from the field: several orders for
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
highlight approve

lane employee {
  step submit title "Submit the claim"
  step correct title "Correct the claim"
}

lane manager {
  decision approve title "Within budget?"
}

lane finance title "Finance team" icon file {
  step pay title "Pay the claim"
  event paid title "Claim paid"
}

submit -> approve
approve -> pay "yes"
approve -> correct "no"
correct -> approve
pay -> paid
```

The elements are those of a flowchart: `step`, `decision`, `event` and `store`. Each one stands in the lane of the one who does
it, between the braces. A lane has a name, and may have a title and an icon. The lanes are drawn in the order of the source.

Links join two elements, in one direction. `..>` draws a dashed one, explained by `legend dashed`.

A process reads from left to right, and its lanes lie one above the other. When it is too long for the width of a page, the
compiler places the lanes side by side and the process reads downward. In a `grid`, give each lane its own rows for the first
layout, or its own columns for the second one.

### State machines

A `states` diagram shows the life of one object: its states, and what makes it go from one to another.

![Order lifecycle](examples/order-lifecycle.svg)

```
states "Order lifecycle"
highlight paid

state draft description "the customer edits it"
state submitted
state paid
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
group payment title "Payment" {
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
highlight cutover

period design 2026-01 to 2026-03 description "target architecture"
period build 2026-03 to 2026-08
event review 2026-02-12 title "Architecture review"
event cutover 2026-09-05 title "Production cutover" description "4 hours of downtime"

section "Second phase"
period decommission 2026-10 to 2027-01 title "Decommission the old platform"
```

An `event` has one date, a `period` has two, right after the name. Then come `title`, `description` and `icon`, as elsewhere.

A date is as precise as what the author knows: `2026`, `2026-03`, `2026-03-15` or `2026-03-15T14:30`, and all of them can be mixed.
When everything happens in one day, `14:30` alone is enough, in the whole source. A period includes its last day, month or year:
`2026-01 to 2026-03` ends with March. An event known to the month stands in the middle of that month.

`section "…"` opens a part with its own rows, on the same scale. It goes on until the next one.

The scale is always proportional to time, and its graduations, from one minute to a thousand years, follow the span. When everything
that matters fits in a corner of it, the empty stretch that takes most of the room is cut: the line is open there, with the length
of what is left out, and the scale is the same on both sides.

The dates decide where everything goes: a timeline has no links, no groups and no `grid`.

### Git graphs

A `git-graph` shows a branching strategy, or the real history of a change.

![GitFlow release cycle](examples/gitflow.svg)

```
git-graph "Release with a hotfix"
highlight main

branch main
commit main "Initial release" tag "1.0.0"
branch develop from main
commit develop "Add the search"
branch hotfix from main title "hotfix/login"
commit hotfix "Fix the login"
merge hotfix into main tag "1.0.1"
merge hotfix into develop
merge develop into main "Release" tag "1.1.0"
```

| Statement | Meaning |
|---|---|
| `branch <name> [title "…"]` | The first branch |
| `branch <name> from <other> [title "…"]` | A branch that leaves the last commit of another one |
| `commit <branch> ["message"] [tag "…"]` | A commit |
| `merge <branch> into <other> ["message"] [tag "…"]` | A merge commit, drawn as a hollow dot |

The order of the lines is the order of time. There is no current branch: each statement names its own. A branch shows its name
as it is written, and `title` gives the real one when it holds other characters, as in `feature/search`.

The compiler refuses a history that git could not hold, or that the drawing could not tell: a merge that brings nothing new, a
tag given twice, a branch without a commit, or a branch that leaves another one before its first commit.

The first branch stays at the top, and the others are ordered to avoid crossings. A git graph has no `grid` and needs no lock
file. Up to 30 commits, its texts stay readable on a page of 1200 pixels, as long as the names of the branches are short.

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
- Layer stacks are not covered yet.

## Development

```sh
cargo test --release   # unit tests, language, reference drawings, large diagrams, 120 random graphs, 60 random data models
cargo run -- build examples/*.trame   # after a deliberate change of the drawing
```

The visual direction and its reference drawings are in [design/](design/tokens.md). Where they differ, the code is right.

## Licence

The code is under the [Apache License 2.0](LICENSE). The AWS Architecture Icons and the Inter fonts are not covered by it:
the icons belong to Amazon Web Services and are published under [CC BY-ND 2.0](assets/aws/LICENSE), the fonts are under the
[SIL Open Font License](assets/fonts/OFL.txt). Details are in [NOTICE](NOTICE).
