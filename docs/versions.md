# Two versions in one drawing

With `delta` on its first line, a diagram shows two versions in one drawing: what is added, removed and changed, and what stays.
Every kind has it, except `timeline`, `gantt`, `git-graph`, `sankey`, `mindmap`, `quadrant` and `classes`.

![Checkout migration to events](../examples/checkout-migration.svg)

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
- In a `swimlane`, what is removed can stand beside the process, even before the step that led to it: the new process is the one that
  reads straight.
- What a removed group holds is removed too. An element that leaves the group and stays is declared where it stands in the new
  version. An added group can hold elements that were already there.
- To replace an element, declare both versions under two names. They are placed next to each other when they share a link.
- The compiler draws the legend of the changes in use. `legend-dashed` and `legend-highlight` add to it, and a highlighted element
  keeps the sign of its change.
- A diagram where nothing changes is an error. A `changed` element without a description, or a `changed` link without a label, is a
  warning: say what changes, as in `"SOAP to REST"`.

In a data model, the fields change too, and the relation of a `ref` follows its field:

![Online store, version 2](../examples/online-store-change.svg)

```
entity order {
  id          uuid                  [key]
  address_id  uuid                  [added, ref: address, label: "receives"]
  total       "integer to numeric"  [changed]
  paid_at     timestamp             [null, removed]
}
```

A field whose `ref` points to another entity is written twice under the same name, `removed` then `added`.

The other kinds have an example too: [flowchart](../examples/release-process-change.svg), [swimlane](../examples/expense-claim-change.svg),
[states](../examples/order-lifecycle-change.svg), [aws](../examples/order-pipeline-change.svg),
[sequence](../examples/sign-in-change.svg), [layers](../examples/hosting-change.svg) and
[tree](../examples/engineering-organisation-change.svg). In a tree, what a removed element holds is removed too, as in a group.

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
