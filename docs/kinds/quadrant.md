# Quadrants

A `quadrant` diagram places items on two axes: priorities by effort and value, risks by likelihood and impact.

| Kind | Elements | Composition |
|---|---|---|
| `quadrant` | `item`, with two `axis` and up to four `quarter` | Each item exactly where its two numbers say, its name around it |

![Risks of the migration](../../examples/migration-risks.svg)

```
quadrant "Risks of the migration"

axis likelihood [from: "Low likelihood", to: "High likelihood"]
axis impact     [from: "Low impact", to: "High impact"]

quarter prepare  [at: top-left]
quarter mitigate [at: top-right, highlight]
quarter accept   [at: bottom-left]
quarter monitor  [at: bottom-right]

item rollback-failure   [likelihood: 6, impact: 89, description: "Restores take six hours"]
item lost-order-history [likelihood: 42, impact: 66]
item replication-lag    [likelihood: 61, impact: 90, description: "Stock levels trail sales by 5 min"]
item duplicate-orders   [likelihood: 74, impact: 65]
item missing-orders     [likelihood: 75, impact: 67]
item broken-links       [likelihood: 14, impact: 32]
item email-delays       [likelihood: 33, impact: 9]
item expired-sessions   [likelihood: 59, impact: 36]
item slow-queries       [likelihood: 95, impact: 13]
```

| Statement | Meaning |
|---|---|
| `axis effort [from: "Low effort", to: "High effort"]` | An axis and the names of its two ends. The first one goes across, the second one up |
| `axis risk "Supply risk"` | An axis without named ends: its title stands at the high one |
| `quarter plan "Plan" [at: top-right]` | The name of a quarter: `top-left`, `top-right`, `bottom-left` or `bottom-right`. Each one is optional |
| `item search "Search" [effort: 30, value: 82]` | An item, with its number on each axis, called by the name of the axis |

Numbers go from 0 to 100, with decimals if needed, and 50 is the line between two quarters: it belongs to the right and to the top.
An item can have a `description`, and one item or one quarter a `highlight`.

A mark is never moved, and keeps its size even when two of them overlap. Items with the same numbers share one, with a bracket before
their names. The compiler places the names instead: on the side of the mark and level with it, above it, under it, or further away with
a line that leads to it, which close marks always have. The plot grows with the number of items, and again when their names lack room.
When a cluster is still too dense, an outline gathers its marks and one list names them, each with its two numbers.

The numbers decide where everything goes: a quadrant has no links, no groups and no `grid`.
