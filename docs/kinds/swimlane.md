# Swimlanes

A `swimlane` diagram shows a process that goes through several people, teams or systems, with one lane for each.

| Kind | Elements | Composition |
|---|---|---|
| `swimlane` | `step`, `decision`, `event`, `store`, in a `lane` | One lane for each participant of a process, across the page or side by side |

![Recruitment](../../examples/recruitment.svg)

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

The process goes straight through a decision that can send it back when there is room for it, and the step that only
leads back stands aside.

A `phase` names a part of the process, across the lanes:

![Opening bike stations](../../examples/bike-stations.svg)

```
phase "Once per city" { permit account map }
phase "For each station" { power solar install register open }
```

It holds the names of its elements, separated by spaces, on one line or on several, and is written outside of the lanes. The phases follow each
other in the order of the source and never share a step of the process, in a `grid` neither. An element can belong to no phase:
it then stands outside of them all.
