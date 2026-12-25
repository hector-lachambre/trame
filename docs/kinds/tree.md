# Trees

A `tree` shows a hierarchy where each element has one parent: an organisation, the breakdown of a cost or of a project, the
folders of a repository.

| Kind | Elements | Composition |
|---|---|---|
| `tree` | `node`, in another `node` | Each element centred on those it holds, down or to the right, leaves in lists |

![Engineering organisation](../../examples/engineering-organisation.svg)

```
tree "Storefront team"

node clara "Clara Bennett" [description: "Head of the storefront", highlight] {
  node felix "Felix Morgan" [description: "Web lead"] {
    node nora "Nora Walsh" [description: "Frontend engineer"]
    node leo "Leo Martin" [description: "Accessibility engineer"]
  }
  node nadia "Nadia Chen" [description: "Payments lead"] {
    node jon "Jon Bell" [description: "Backend engineer"]
  }
}
```

An element holds others between its braces, at any depth, so there is no link to write and no `grid`. A tree has one root, and the
children keep the order of the source. An element that holds others is a box, and a leaf is a text.

`direction` is `down` or `right`. Without it, a tree goes down up to three levels and to the right from four, unless the page would
be wider than 1600 pixels, wider than 2.25 times its height or higher than wide, and the other direction does better. When the tree
goes down, the leaves of an element hang from it in a list, on one side or on both, in as many lists as the proportions of the page
ask for. On both sides, they are read by rows, from left to right, and an odd last one stays in the left column.

When the tree goes to the right, a leaf whose description is a quantity, as in `description: "780 kB"`, has it on the line of its
name, and the quantities of a level share a column:

![What a web page weighs](../../examples/page-weight.svg)

[Opening a second warehouse](../../examples/warehouse-opening.svg) has five levels and branches of very different sizes.
