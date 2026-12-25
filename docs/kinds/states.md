# State machines

A `states` diagram shows the life of one object: its states, and what makes it go from one to another.

| Kind | Elements | Composition |
|---|---|---|
| `states` | `state`, with `start` and `end` in the links | From the initial state to the final one, loops beside their state |

![Order lifecycle](../../examples/order-lifecycle.svg)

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
A shared one stands after all the states that lead to it.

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
