# Sankey diagrams

A `sankey` diagram shows where a quantity comes from and where it goes: a budget, an energy balance, the visits of a site.

| Kind | Elements | Composition |
|---|---|---|
| `sankey` | `node`, in a `stage` or not | Bars from left to right, joined by flows as wide as their quantity |

![Monthly cloud costs](../../examples/cloud-costs.svg)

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

A flow goes to a later stage, and can skip some. It has one source, one target and no other text than its quantity, and two nodes have one flow between
them at most.

The stages are optional, but they hold every node or none. [Without them](../../examples/household-waste.svg), each node stands after
the last one that leads to it.

Each node shows its total, which the compiler adds up without rounding. `unit: "k€"` on the first line writes a unit after it.

Each flow shows its quantity near its start, in the same format, unless it makes the whole total of its source, written beside it.
A quantity interrupts a flow too thin to hold it, at the first place where nothing else is near. When a crowded drawing has no such
place, a browser still shows the quantity under the pointer, as for every flow.

When a node receives more than it sends, or the opposite, its bar takes the larger of the two and a warning gives the
difference. A first or a last node only has one side, so it never gets this warning.

The compiler orders the nodes and their flows to avoid the crossings, the widest first, then keeps the flows as level as it can.
The order of the lines does not impose anything, there is no `grid`, and no lock file is needed.

All the heights of a drawing share one scale. A flow too small for it is drawn one pixel high, with a warning. A quantity that comes
back to where it started is an error: a second node shows its return.
