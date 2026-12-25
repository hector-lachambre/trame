# Data models

An `entities` diagram shows tables, or only the names of the entities for a conceptual model.

| Kind | Elements | Composition |
|---|---|---|
| `entities` | `entity` | Tables near the ones they are related to, with no direction |

![Online store](../../examples/online-store.svg)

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

The full source of the drawing is in [online-store.trame](../../examples/online-store.trame).

Each line of an entity is a field: its name, its type, then its options among `key`, `unique` and `null`. A type of several words
goes between quotes: `"double precision"`.

`ref: customer` makes the field a foreign key and draws the relation, with an optional `label`. Its cardinalities come from the field: several orders for
one customer, at most one when the field is `unique` or the only key, and `null` makes the customer optional.

A relation can also be written on its own, with `1`, `0..1`, `*` or `1..*` on each side. The ends are drawn in crow's foot
notation.

The label reads from the referenced entity to the one that holds the key ("customer places order"), or from left to right when
the relation is written on its own. Where the drawing makes it read upward or leftward, a triangle after the label shows the
direction, as in UML.
