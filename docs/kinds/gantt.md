# Gantt charts

A `gantt` diagram shows the schedule of a project. The author writes how long each task takes and what it depends on. The compiler
computes the dates, the critical path and the slack.

| Kind | Elements | Composition |
|---|---|---|
| `gantt` | `task`, `milestone` | One row for each task, in the order of the source, on a scale proportional to its working days |

![Schedule of a website redesign](../../examples/website-redesign.svg)

```
gantt "Office move" [start: 2027-03-01, legend-highlight: "What the team waits for"]

task lease "Sign the lease" [duration: 1w]
task works "Fit out the rooms" [duration: 4w, description: "walls, lighting, kitchen"]
task network "Install the network" [duration: 2w]
task furniture "Order the furniture" [duration: 3w]
task move "Move the desks" [duration: 3d]
milestone opening "Opening day" [highlight]

lease -> works -> move -> opening
lease -> network -> move
lease -> furniture -> move
```

| Statement | Meaning |
|---|---|
| `task design "Design" [duration: 2w]` | A task and how long it takes, in days (`3d`) or in weeks (`2w`) |
| `milestone launch "Launch"` | A moment that takes no time, drawn as a diamond |
| `design -> build -> launch` | Dependencies: each task starts when all those it depends on are finished |
| `section "Development" { … }` | Tasks under one title |

| Option | Meaning |
|---|---|
| `start: 2027-03-01`, on the first line | The first day of the schedule |
| `language: fr`, on the first line | The dates and the legend are in French |
| `duration: 2w`, on a task | How long it takes. Every task has one |
| `start: 2027-04-12`, on a task | It starts on this date, and not before |
| `date: 2027-04-19`, on a milestone | It is reached on this date |
| `description: "…"` | A second line under the name |
| `legend-highlight: "…"`, on the first line | Why a row is highlighted, written under its name |
| `highlight` | The one row the reader should see first |

## Dates

A schedule counts working days, from Monday to Friday. `1w` is five of them, so a task of one week that starts on a Wednesday
finishes on the next Tuesday. The scale has no weekends either: two tasks of one week have bars of the same length, wherever they
start.
Public holidays are not known: make the task longer, or give a `start` to the one that follows.

A task without any dependency starts on the first day. The others start on the working day after the last task they depend on. A
milestone is reached at the end of that last day, and what depends on it starts on the next working day.

A date written on a task or on a milestone is imposed. The compiler refuses it when what comes before is not finished by then, and
gives the first date that is possible.

Each row has the name of the task and its dates, beside the bar or around it. The day when everything is finished stands at the
top on the right, over the name of what finishes last.

Without a `start` on the first line, the schedule has no date at all: its days are counted, `Days 4 to 8`, or its weeks when every
task takes whole ones. This suits a plan whose first day is not decided.

## Critical path and slack

The critical path is made of the tasks that cannot be late without moving the end of the schedule, or a date that is imposed. They
have full bars. There can be more than one path.

The slack of another task is how long it can be late without any effect on these. It is written after its dates, and its bar is only
outlined. An imposed date holds what comes before it: a task that must be finished for a milestone
of 19 April has a slack that stops there, even if the project goes on until July.

The compiler refuses tasks that wait for each other, and names them.

## Limits

A dependency always goes from the end of a task to the start of another one, and has no label. The progress of the tasks and the
people who do them are not drawn: a `description` can say who. The dependencies are not drawn either, because lines between the
rows of a long schedule cannot be followed. They decide the dates, and a browser that opens the SVG file itself names the tasks a
row waits for when the pointer is on it.

The dates decide where everything goes: a schedule has no groups and no `grid`. The rows keep the order of the source, so tasks
written in the order of their dependencies read from the top left to the bottom right.
