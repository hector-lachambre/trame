# Timelines

A `timeline` diagram shows what happened or what is planned: a roadmap, an incident report, the history of a project.

| Kind | Elements | Composition |
|---|---|---|
| `timeline` | `event`, `period` | Lines on a scale proportional to time, with events planted on them and periods as thick parts of them |

![Checkout incident of 12 May](../../examples/checkout-incident.svg)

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

A period is a thick part of the line that covers exactly its dates, with its text underneath. One that is too short to show how long
it lasts has its duration in words: `2 to 4 Jul 2027, 3 days`. Periods that overlap are on several lines, and there are never more
lines than periods at the same time.

An event is a pin on the line. Its text stands over it, and goes up when there is no room beside its neighbours. Events that are too
close to be told apart share a pin, in the order of time.

`section "…" { … }` gathers entries on lines of their own, beside their title and on the same scale.

The scale is always proportional to time, and its graduations, from one minute to a thousand years, follow the span. When everything
that matters fits in a corner of it, the empty stretch that takes most of the room is cut: the line is open there, with the length
of what is left out, and the scale is the same on both sides.

The dates are written in English, or in French with `language: fr` on the first line, as in
[the festival of a village](../../examples/festival-de-village.svg).

The dates decide where everything goes: a timeline has no links, no groups and no `grid`.
