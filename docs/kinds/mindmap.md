# Mind maps

A `mindmap` shows the ideas around one subject: the preparation of an event, the scope of a project, the revision of a course.

| Kind | Elements | Composition |
|---|---|---|
| `mindmap` | `idea`, in another `idea` | The subject in the middle, branches of the same height on both sides of it |

![Launch of a mobile application](../../examples/product-launch.svg)

```
mindmap "Photosynthesis" [subtitle: "Biology, first year"]

idea inputs {
  idea light { idea pigments }
  idea water "Water from the soil"
  idea carbon-dioxide "Carbon dioxide from the air"
}
idea products {
  idea oxygen "Oxygen from water"
  idea carbohydrates { idea starch  idea sucrose  idea cellulose }
}
idea calvin-cycle "Calvin cycle" {
  idea fixation "Carbon fixation" [description: "Catalysed by Rubisco"]
  idea reduction [highlight]
}
```

The title of the diagram is the subject, and `subtitle` goes under it, in the same shape. An idea holds others between its braces, at
any depth, so there is no link to write and no `grid`. Its `description` is a short explanation under its text. Without a
`highlight`, the subject itself stands out.

The compiler cuts the list of main branches in two parts of the same height: the first ones are on the left from top to bottom, the
next ones on the right. A main branch is never divided, so a very large one is better written as several. The page is at most 1584
pixels wide, with shorter lines when that is enough, and grows beyond when the texts cannot be cut further.

[Photosynthesis](../../examples/photosynthesis.svg) has four levels and explanations, and [Moving house](../../examples/moving-house.svg) eight
main branches.
