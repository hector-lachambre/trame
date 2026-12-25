# Flowcharts

Steps and decisions, from one event to another.

| Kind | Elements | Composition |
|---|---|---|
| `flowchart` | `step`, `decision`, `event`, `store`, `person`, `external` | A main path that goes down or folds, and never climbs |

![Life of a support ticket](../../examples/ticket.svg)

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

The main path is the longest one, and it runs as straight as it can: a step that leads back stands beside it, as in
[a refund request](../../examples/refund-request.svg). An end that several branches reach stands after all of them, in the middle
or in line with the main path. The answer of a decision is written where its branch leaves.

Each corner of a decision has a single line. A step that leads back to it takes a free corner, or joins the link that already
comes in: only links with a text of their own, or more than three answers, can make two lines share a side.
