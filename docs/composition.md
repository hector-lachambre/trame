# Composition

## Lock file

The first compilation writes the composition it found in `diagram.trame.lock`, next to the source. Commit it: the next
compilations reuse it, which takes a few milliseconds, and the elements keep their places on every machine and after an update of
`trame`.

A new title, icon, highlight or theme keeps the composition. A new element, group, link or phase makes the compiler look for another
one, as does `trame build --recompose`. A source with a `grid` needs no lock, and the kinds without a `grid`
never write one.

The same version of `trame` always writes the same bytes. In CI, `trame check --up-to-date docs/*.trame` fails when the SVG next to
a source is not the one that `trame build` writes, because the source has changed or because the drawing was edited by hand. A new
version of `trame` can change a detail of the drawings: build them again when you update it.

## Spacing

Distance says what belongs together. The compiler deduces families from the links (parallel branches, an element that only
serves another one, siblings, steps of a chain) and sizes each gap from them: 40 between siblings, 112 between strangers. Each
level of nested groups also has more air than the groups it holds, inside and around its frame.

## Steps of the compiler

1. **Composition** (`graph/place.rs`, `graph/profile.rs`): simulated annealing from fixed seeds explores hundreds of thousands
   of placements against an estimate of the final quality, with the weights of the kind of diagram.
2. **Routing** (`graph/route.rs`): each link takes the cheapest path through the lanes between cells. Nothing has a size yet.
3. **Dimensions** (`graph/layout.rs`, `graph/families.rs`, `graph/labels.rs`): gaps follow the families, lanes get the room
   their links need, and grow until every label fits. In a hierarchy of classes, each row then takes its own columns
   (`graph/bands.rs`), with every parent in the middle of its children.
4. **Choice** (`graph/mod.rs`): the drawings are scored on crossings, bends, parallel links, links through foreign groups,
   length, proportions, width and empty areas. The best ones are then modified and drawn again, as long as the score improves.
5. **Relaxation** (`graph/relax.rs`): curved links become elastic ropes, pushed away by elements and by each other.
6. **Audit** (`graph/audit.rs`): a drawing where a link runs over an element, or where a label touches anything, is refused.

Steps 1 to 4 use every core. The results are compared in a fixed order, so the number of cores changes nothing.

Text is measured with the embedded Inter fonts, which are also written in the SVG. A glyph they lack is an error.
