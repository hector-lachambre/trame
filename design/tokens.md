# Trame visual specification

The three reference SVGs use `light`. Switch to `dark` by token, keeping every coordinate. Units are SVG user units at 1 px per unit. The origin is at the top left. All strokes are centred, fully opaque, with round caps and joins unless specified. Coordinates in the typography rules are alphabetic baselines.

## Colour

| Token | light | dark |
| --- | --- | --- |
| `canvas` | `#FFFFFF` | `#101925` |
| `surface` | `#FFFFFF` | `#1B2A3D` |
| `shape` | `#E6EEF6` | `#24374D` |
| `group.1` | `#F3F7FB` | `#162334` |
| `group.2` | `#EAF1F8` | `#1C2C40` |
| `group.3` | `#E1EAF4` | `#22354B` |
| `group.4` | `#D9E5F0` | `#283E56` |
| `frame` | `#C6D4E1` | `#485F79` |
| `outline` | `#91A5BA` | `#8098B3` |
| `ink` | `#15253B` | `#F2F6FC` |
| `secondary` | `#394E64` | `#C2D1E2` |
| `symbol` | `#304961` | `#D8E6F7` |
| `link` | `#3E536B` | `#C2D1E2` |
| `lifeline` | `#94A9BC` | `#7089A4` |
| `accent` | `#244EDD` | `#99B6FF` |
| `onAccent` | `#FFFFFF` | `#101F39` |
| `onAccentSecondary` | `#F3F6FF` | `#1A2B4B` |
| `sectionRule` | `#ACC0F8` | `#526CAA` |

Use solid sRGB fills. The lowest text contrast across these pairings is 5.48:1 in light (`secondary` on `group.4`) and 6.10:1 in dark (`onAccentSecondary` on `accent`), rounded down. Use `accent` as text only on `canvas`. Reserve it for one focal node or, in a sequence without a focal participant, the first section divider.

## Typography

Use the bundled Inter Regular, Medium and SemiBold faces. Shape the complete run with kerning, normal tracking and no synthetic weights. Measure advances for layout and glyph bounds for collisions. Embed the three WOFF2 faces in browser SVGs and load the matching TTFs into the renderer.

| Text | Size | Weight | Line height | Colour |
| --- | ---: | ---: | ---: | --- |
| Diagram title | 38 | 600 | 48 | ink |
| Diagram subtitle | 20 | 400 | 28 | secondary |
| Group title | 21 | 600 | 28 | symbol |
| Node name, participant, decision | 22 | 600 | 28 | ink |
| Node description | 18, up to 20 in a dense diagram | 400 | 24 | secondary |
| Edge label, message, legend | 18 | 500 | 24 | ink |
| Section title | 21 | 600 | 28 | accent or ink |

Keep the supplied case. Break at spaces, prefer the fewest lines, then minimise the difference in line widths. Keep paths and event identifiers intact. Expand the grid for an unbreakable run. For small screens, provide a larger view if an 18 px label would fall below 14 display pixels.

## Canvas and groups

- Fill the whole viewBox with `canvas`. Reserve 48 on each side including the bottom. Align the first title baseline to (48, 76). The first available diagram row begins at y = 128. Centre the composition within the remaining space.
- Put an optional subtitle at (48, 112) and move the diagram down 32. Each additional title or subtitle line adds its line height to everything below it. Omit empty fields.
- Right-align the legend to width − 48, baseline 70. Its line sample is 54 long, centred at y = 64, tip 18 before the label. Use the actual shaft and head. Round the measured label width to the nearest 2 px. Separate entries by 32. If the title has less than 40 clearance, move the legend below the header, left-align its sample at 48 and allocate 40 more height. Explain only encodings supplied by the diagram.
- Frame a group with a 1.5 `frame` stroke and radius 32. Starting at depth 1, use `group.1` through `group.4` and repeat `group.4` beyond depth 4. Inset content by 40 on the left, right and bottom and 80 at the top. Place the title at (40, 49) relative to the frame. Each additional title line adds 28 to the top inset.
- At each boundary crossing, interrupt the frame for 24 centred on the route. Use a 3 wide stroke in the parent fill with butt caps, then draw the route. Keep the title and its 16 px clearance free of links.

## Nodes

Round width and height up to multiples of 8. Use the maximum width in each column and maximum height in each row. Expand the outline with its cell and centre the content again. All visible outlines and internal seams are 1.75 wide. In the table, `w` and `h` are the final dimensions. Padding is the minimum horizontal and vertical inset for the content.

| Role | Fill | Stroke | Shape and radius | Minimum size | Padding x / y | Default icon |
| --- | --- | --- | --- | --- | --- | --- |
| service | surface | outline | Rectangle, 20 | 240 × 128 | 24 / 16 | service |
| store | shape | outline | Cylinder, cap depth 18 | 240 × 128 | 24 / 12 below lid | none |
| queue | shape | outline | Rectangle, 32, two curved seams | 240 × 128 | 40 / 16 | queue |
| person | none | none | Open box, 0 | 136 × 128 | 8 / 8 | person |
| external | none | none | Open box, 0 | 144 × 128 | 8 / 8 | external |
| decision | shape | outline | Rounded diamond, offsets below | 336 × 184 | 16 / 12 inside sloping edges | none |
| event | surface | outline | Stadium, h / 2 | 144 × 64 | 32 / 16 | none |

### Content placement

Use the centre of the node as (0, 0). Centre every line horizontally. The pictogram may be overridden independently of the role. The gateway uses `gateway` and the three branches use `repo`.

- With an icon and description, set the name baseline at +16 and description at +43. The icon's bottom edge sits at −14. Add 28 for each extra name line and 24 for each extra description line, shifting the whole stack up by half the added height.
- Use size 32 for enclosed nodes below 160 high, size 40 for taller ones and for open nodes. Centre the icon at (0, −14 − size / 2). Scale the 24 × 24 viewBox uniformly, including the 1.75 `currentColor` stroke. Resolve it to `symbol` before rasterisation.
- If the entire row has no description, lower the icon and name by 14. If any sibling has a description, keep the name baselines aligned, as for Stripe and Carrier API. Text alone uses baseline +8, shifted up by 14 per additional name line.
- A focal node keeps its geometry. Replace fill and outline with `accent`, name and icon with `onAccent`, description with `onAccentSecondary`. Draw seams in `onAccent`. An open focal node gains a radius 20 enclosure and service padding. Only the flagged node gets this treatment.

### Shape construction

Use local coordinates from the top left for these paths.

- Start the **store** at (0, 18). Draw the top cubic to (w, 18) with controls (0, −6) and (w, −6). Continue vertically to (w, h − 18), then mirror the top curve across the horizontal centre and close. For the lid seam use controls (0, 42) and (w, 42) from (0, 18) to (w, 18). The name and description baselines are h / 2 + 10 and h / 2 + 37. With only a name use h / 2 + 22.
- Draw the left **queue** seam from (34, 0) to (34, h) with cubic controls (4, 0) and (4, h). Reflect it across x = w / 2 for the right seam.
- For a 336 × 184 **decision**, draw the top right quadrant with `M168 0 Q174.658 0 186 6 L324 79 Q336 85.348 336 92`. Reflect across both centrelines, join into one closed path and scale coordinates by w / 336 and h / 184. Keep stroke width constant. Centre the question on one or two lines, with baselines +8 or −6 and +22 relative to the centre. Grow until the padded text fits.
- Centre the **event** name on baseline +8. Use a single outline for start and a second 1.75 outline inset 6 with radius h / 2 − 6 for end. Reserve 8 extra horizontal padding at each end for the double outline.

## Links and labels

Use a 2.75 `link` shaft, solid by default. Start and finish normal to the node boundary. Put each endpoint 1 outside the outline centreline, or exactly on the reserved box for an open node. Use the actual curve for cylinder and diamond intersections. There are no port marks.

**Arrowhead**

Fill with `link`, no stroke. The tip is (0, 0), pointing along +x. End the shaft 11 before the tip for a 1 px overlap at the notch. Rotate this path to the approach tangent and translate to the tip.

```svg
M0 0 L-13 6.5 Q-14.5 7 -14 5.5 L-12 0 L-14 -5.5 Q-14.5 -7 -13 -6.5 Z
```

**Dashes**

Use a 9 dash and a nominal 8 gap, phase 0. Fit whole dashes to the shaft so both ends carry ink. For shaft arc length L ≥ 24, use `n = max(1, round((L - 9) / 17))` gaps and `gap = (L - 9 * (n + 1)) / n`. Round the gap to 0.001 for SVG. Reserve at least 35 from source to tip for a dashed link. The legend uses a shaft of 43 and three dashes.

**Routing**

- Keep 24 between unrelated centrelines and 20 between a centreline and any unrelated node. Reserve at least 32 between ports sharing a side and 16 from the end of a rounded corner. Prefer straight runs between aligned ports.
- For organic links, fit cubic Béziers to the relaxed path. Constrain the first and last control vectors to the port normals, and keep tangents continuous through intermediate knots. For a clear S bend with parallel endpoint tangents, use source and destination control distances of 0.50 and 0.52 times the axial shaft span, rounded to the nearest pixel with halves rounded up. The two Kafka branches use 42 and 43 for an 83 span. Mirror paired branches about the source centreline.
- For orthogonal links, replace each bend with a tangent quarter circle of radius `min(32, incoming / 2, outgoing / 2)`. Keep at least 16 straight before a head. The correction loop has two radius 32 bends. Its vertical run sits 128 to the right of the decision tip.
- Avoid crossings. When unavoidable, route the straighter edge over the other. Break ties in source order, first on top. Omit 8 of the lower centreline on each side of the intersection, preserving the dash phase. No jump arc or junction dot. Keep crossings at least 24 from a head or bend.

**Labels**

Place text without a box. Centre a horizontal label between ports, baseline 14 above the run. For a vertical run set the baseline 6 below its midpoint, left edge 16 to its right. Mirror to the left with end alignment on a right-hand return. Keep at least 8 of clear space around glyphs, including heads, frames and other labels. Shift along the run first, then enlarge the gap in multiples of 8. When crossing a frame, centre the label on the clear side. On a curve use a horizontal tangent as the guide and allow 2 of optical adjustment.

## Sequence diagrams

- Divide the width inside the 48 margins into equal lanes. Participant centres are `48 + (i + 0.5) * pitch` for zero-based i. At 1200 with four participants the pitch is 276. Allow at least 20 on each side of an adjacent message and 24 on each side of a participant name. Widen all lanes equally if needed.
- Leave participants unframed. Use a 40 icon centred at y = 148 and a name on baseline 203. The Browser actor uses the browser icon, Application uses service, Identity provider uses key and Directory uses store. For an explicit focal participant, set only its icon and name to `accent`.
- Start lifelines at 228. Stroke 1.75 in `lifeline`, dash 5, gap 7. Draw behind messages. Extend to 24 after the final message, trimming to the last complete dash. At an intervening label, remove the dashes touching the region from 36 above the message to the message itself. Preserve the phase. The sign-in arrow crosses the Application lane with its lifeline interrupted between 377 and 420.
- First message y = 288. Advance 64 per message plus 24 per extra label line. Use the standard shaft, head and label. Put the tip exactly on the receiving lifeline and start exactly on the sending lifeline. Dashed returns use the same fitted pattern. The source defines whether a message is dashed.
- For a self-call, leave to the right, turn twice with radius 16 and return 40 below the start. Use total width `max(96, ceil8(label width + 48))`, where ceil8 rounds up to the next multiple of 8. Centre the label over the outgoing straight segment. Advance 64 from the return. Mirror for the last lane.
- Place a section rule 40 below the preceding message. Left-align the title at x = 48, baseline rule y + 7. Begin the 2 wide rule 20 after the measured title, rounded to the nearest pixel, and end at width − 48. Use `accent` and `sectionRule` for the first section without a focal participant. Otherwise use `ink` and `frame`. Lifelines go through the rule, and stop 16 around the title when it stands on one. The next message sits 80 below the rule.
- A section that starts more than 360 below the names repeats them, without icons: 20 SemiBold, baseline 54 below the rule. The next message then sits 80 below this baseline.
- An asynchronous message has an open head of 13 × 14 with the stroke of its line. Calls and replies keep the filled one.
- Past 1440 of width, lanes take the room they need and labels are at 20, on two lines past 190. Below, they are at 18 and break past 320.
- A fragment is a frame of radius 12 with the fill of a group of its depth and a 1.5 stroke in `outline`. It reaches 28 past the lifelines of its messages and 14 past a nested fragment. Its operator sits in a cut tab of 30, 18 SemiBold in `ink`, and each condition between brackets, 18 Medium in `secondary`. Cases are separated by a dashed line.
- Sections all look the same: in `accent`, or in `ink` when a participant is highlighted.

## Architecture deltas

The drawing is the one of an architecture. A change is a sign first, so that it reads in greyscale, then a colour.

| Token | light | dark | Use |
| --- | --- | --- | --- |
| `added` | `#12703F` | `#74D69B` | Sign, outline, icon and link |
| `added_fill` | `#E4F4EA` | `#173A2E` | Fill of an added element |
| `removed` | `#B4281E` | `#FF9A8F` | Sign, outline, icon, link and the line through a name |
| `changed` | `#8A5600` | `#F2C063` | Sign, outline, icon and link |
| `changed_fill` | `#FCF0D9` | `#3B3120` | Fill of a changed element |
| `unchanged` | `#6F8399` | `#8098B3` | Outline, icon and link of what stays |

The signs contrast with `canvas` by at least 6.15:1 in light and 8.65:1 in dark. `ink` and `secondary` on both fills stay over 7.5:1.
`unchanged` stays over 3:1 on every group. A theme whose signs or texts fall under 4.5:1 is refused.

- **Signs:** a disc in the colour of the change with a plus, a minus or a tilde in `canvas`, strokes of a fifth of the radius, 2.25 at
  least. Radius 13 on an element, 11 before the title of a group and in the legend, 10 before a label. 7 between a sign and its
  text.
- **Place on an element:** centred 9 inside the top right corner, under the lid for a store (18 below the top), on the right of the icon for an
  element without an outline. A ring of 3 in the colour behind separates it from the outline. Links stay 40 from a corner, against
  28 elsewhere, so that an arrowhead never touches a sign.
- **Added and changed elements:** their own fill, outline 2.25 wide.
- **Removed elements:** no fill, outline 2.25 wide, and a line through the name, 0.29 of the font size above the baseline and 0.09 of it
  thick. The line is under the letters. Descriptions are not crossed out.
- **Unchanged elements:** usual fill, outline 1.75 wide in `unchanged`, name in `secondary`.
- **Links:** 2.75 wide in the colour of their change, 2.25 in `unchanged` otherwise. The sign comes before the label, and stands alone
  when there is none. Dashes keep the meaning the author gives them: a removed link is never dashed for being removed.
- **Groups:** the usual fill, the frame 1.75 wide in the colour of the change, the sign before the title.
- **Highlight:** the fill of the accent replaces the one of the change. The sign and the line through the name stay.
- **Legend:** Added, Removed, Changed, only those in use, then the entries of the author.
- **Dense diagrams:** labels and legend grow from 18 to 20 with the descriptions. Spacing gets tighter, but never under 56 between two
  linked elements, where a dashed link still shows three dashes.

## Data models

- A table has a 56 header in `shape` with its title in `ink`, left-aligned 20 from the edge, then one row of 32 per field, with 8 above the first and under the last. Radius 16, outline `outline`. The highlighted one has its header and its outline in `accent`, and its title in `onAccent`.
- Three columns, 16 apart: marks (`PK`, `FK`, `UK`, 17 SemiBold in `symbol`), names (19, Medium for a key) and types (19 in `secondary`). `NULL` is a word of its own, 15 Medium, 10 after the type. All the tables of a diagram share their width and the start of their columns.
- The ends of a relation are in crow's foot notation, inside a run of 32 that stays straight. Labels keep 5 of clear space around these symbols. No arrowhead.
- A label that reads upward or leftward gets a solid triangle of 10 with a gap of 6, ahead of the text on a flat run, between the text and the line on an upright one. Two relations between the same entities both get one as soon as one of them needs it.
- The relation of an entity with itself goes around its top right corner.

## Swimlanes

- The lanes touch each other in a single frame of radius 24, filled with `group` at depth 0. The outline, the lines between two lanes and the edge of the titles are in `frame`, 1.5 wide.
- The titles stand on a band filled with `group` at depth 2: at the left when the process reads from left to right, at the top when it reads downward. They use the style of the group titles in `symbol`, centred, and wrap from 152 on. The band keeps 24 on the sides of the widest title and 16 above and below the highest one. An icon of 32 stands above its title, with a gap of 6.
- A lane keeps 32 around its elements. It is as high as its highest stack of elements, and takes one row more only when the drawing gets clearly better with it, for example to give a link its way.
- A link that enters another lane opens a doorway of 24 in the line between them. It goes straight across a lane it has nothing to do with, unless a detour there saves a crossing.
- The texts of the elements wrap from 184 on, whatever the size of the diagram. Each side of a decision has a single line, on the tip of its vertex: what comes in does not share it with an outcome, and links that enter by the same side join before it, under one arrowhead. A link with a text keeps a line of its own.
- The process reads downward when its lanes side by side give a clearly better drawing, in particular when the other layout is wider than 1960, where the labels fall under 11 on a page of 1200.
- Parallel steps are entered from one side and left by the opposite one, and the links that gather them are nested. When one branch of a step ends in its lane and another goes on in it, the one that goes on runs straight ahead.
- The labels of the links stay out of the band of the titles.

## State machines

- A state is a box of radius 20, at least 88 high with or without a description, so that a row of states has one height. The highlighted one is solid `accent`, as elsewhere.
- The initial state is a solid disc of 28, the final one a ring of 36 with an edge of 2.75 and a disc of 22 inside. Both are in `link`, the colour of the transitions.
- Three transitions at most share a final disc. With more of them, each one ends on its own disc.
- A composite state is a frame, with its title at the top left and its own discs inside. The main path enters and leaves the frame in line with these discs.
- Labels are 18 Medium in `ink`. Beyond 192 wide they take several lines of 24, broken before `[guard]` and `/ action` first. Several lines are centred above or below a flat run, and start from the line beside an upright one. A shorter label can take two lines beside an upright run that has no room for one.
- Two labels of different transitions, one under the other, keep 20 between them, so that they never read as a single text.
- A transition of a state to itself leaves one side, goes 40 away and comes back 36 further, clockwise, with corners of 16. Its label is 12 from it. It keeps 18 of clear space, and rather uses a side without any other transition.
- The main path, from the start to the end, reads down or to the right with as few bends as possible. Going back is normal and costs no more than any other transition.
- No colour of its own: the kind only uses `link`, `ink`, `accent`, `outline`, `shape` and the frame colours.

## Timelines

- The scale is 1104 wide up to 10 entries and 1504 from 22 on, less the column of the section titles. It is proportional to time and starts on a graduation. The finest graduation with room for its labels is taken, never finer than the dates of the source: minutes, hours, days, weeks from Monday, months, quarters, years and up to thousands of years.
- Its labels stand once, at the top: 16 Regular in `secondary`, under the day, month or year they belong to (16 SemiBold in `ink`). An instant has its label on its graduation, a month in the middle of its column.
- Each section starts under a rule of 1.5 in `frame`, 24 above its content. Its title is level with its first line, 21 SemiBold in `ink`, at most 176 wide.
- A line is 2 wide in `outline`, with graduations of 1.25 that are 10 high. The ones that would touch a bar or a pin are left out.
- A period is a bar on the line, at its exact width: `unchanged`, square ends, 10 high, and down to 4 when it is narrower than 20. Under 2 it is not drawn. From 20 wide on its text stands right under it. A narrower one has a stem of 1.75 in `lifeline` to its text, which ends with its duration. A gap of 2 in `canvas` parts two bars that touch.
- Periods that overlap are on several lines, and never more of them than periods at the same time.
- An event is a pin over the line: a stem of 1.75 and a head of radius 5.5 in `link`, 7 when it is highlighted. Its text is over it. Events less than 16 apart share a pin, whose head is as long as the time between them, with 10 between their texts.
- A text has its title (18 SemiBold in `ink`), its dates and its description (16 Regular in `secondary`), at most 248 wide. It is centred on what it names, and aligned with one side of its stem when a neighbour pushes it further than a fifth of its width. Two texts keep 24 between them, a text and a stem 10. A text without room goes one level further from the line, 14 beyond the previous level, on as few levels as possible.
- What is highlighted is in `accent`: the title, the pin or the bar.
- When two moments are less than 16 apart and an empty stretch takes more than half of the scale, the stretch is cut to 152: the line is open between two slanted strokes, with the length left out at the top, among the labels. "over" says that this length is rounded down.
- Dates leave out the year, and the day, when all the entries share it: the scale says it.

## Gantt charts

- The drawing is 1104 wide up to 10 tasks and 1504 from 22 on. The scale counts working days one after the other, without the weekends. Its columns are days up to 10 of them, then weeks, months and years, one in two shaded in `group.1`. It is repeated at the bottom when the rows are 640 high or more.
- A row is a bar and its text, 60 high at least up to 8 tasks and 46 from 30 on. A bar is 10 high with a radius of 3: solid `accent` on the critical path, otherwise `shape` with an outline of 1.25 in `link`. A milestone is a diamond of 9 from its middle to its points, solid or outlined in the same way.
- The text is 14 to the right of the bar, or to its left when it takes less height there. Without room on either side, the name and the dates stand 5 over the bar and the rest 5 under it.
- It has the name (18 SemiBold in `ink`), 12 further the dates and the slack (16 Regular in `secondary`), then the description. No link is drawn: the tasks it waits for are in a `title` around the row, which a browser shows under the pointer. A highlighted name is in `accent`, over its meaning.
- A section is a band in `shape`, 12 wider than the scale on both sides, with its title and its dates.
- The end of the schedule stands at the top on the right, as large as the title and in `accent`, over the name of what finishes last. The legend is on the left, and says that the slack is in working days.

## Git graphs

- One lane per branch, 56 apart at least, more when texts sit between two lanes. The first branch is at the top. A lane is used again once its branch is over, but not at once by a branch with another role (`feature/`, `bugfix/`), which would look like the same work. A branch that only has to do with one permanent branch stays out of the space between two of them.
- Lines are 3 wide in `link`, those of the highlighted branch in `accent`, its curves included. Permanent branches start 32 before the first commit, without a curve, and go to the right edge.
- A commit is a dot of radius 6.5 in `ink`, 8 with a version, `accent` on the highlighted branch, with 3.5 of `canvas` around it. A merge is the same dot. Only the commits that say or merge something have one. The others are dashes on the line, 21 on each side of their moment, except on a permanent branch and where another branch starts: the line is full there.
- A curve is a cubic Bézier that leaves a line and joins the next one flat. A branch leaves just after its commit, a merge arrives just before its own. Its width is 56 plus 0.4 times the height it climbs, up to 176. When this makes the drawing more than 10% wider, or wider than 1800, all the curves are narrowed in the same proportion, and those of a branch stay alike. Handles are half the width, up to three quarters on a high narrow curve, for a radius of 26 at its ends.
- Branches that leave the same commit on the same side part at once: each one is 28 wider than the next higher one, and the highlighted one is on top. Where a curve crosses a lane, it is interrupted by 8 on each side of the line.
- The step between commits is the largest one from 144 down to 36 that fits a canvas of 1200, or the smallest width of a longer history. Each commit then moves towards the middle of its neighbours, as far as the texts allow.
- Names are Medium in `ink`, `accent` for the highlighted one, in the size of the messages. A name is at the height of its line: in the margin, aligned on the right, when the branch starts in the first quarter of the history, else before or after the line. Dashes of 32 at least, 10 from the name and from the line, lead to it. Where none of these places is free, the name is above the start of its line.
- Messages are 18 Medium in `secondary`, on three lines at most, 184 wide, then 152 and 128 when the drawing is wider than a page. They start 18 from the line, outside the first and the last lanes, on the side with the fewest curves for the others. They are centred on their commit, or aligned with it on the side that its own curves leave free. Past a canvas of 1440, they change sides where it saves room.
- A tag is SemiBold in `ink`, without a frame. It is always the closest to the commit, before the message.
- Two texts keep 24 between them, a text and a curve 18, a text and a commit 12, measured at each height. From 14 to 24 commits, all the texts grow from 18 to 22, since a page of 1200 pixels shrinks the drawing.

## Reference dimensions

| Target | Canvas | Column centres | Row centres | Cell sizes |
| --- | --- | --- | --- | --- |
| Order processing | 1264 × 872 | 116, 400, 792, 1144 | 272, 496, 720 | Widths 136, 240, 240, 144 and height 128 |
| Release promotion | 1200 × 768 | 272, 816 | 232, 584 | 336 × 184 |
| Sign in with an organisation account | 1200 × 904 | 186, 462, 738, 1014 | Message ordinates above | Lane pitch 276 |

The Commerce platform frame begins at (240, 128) and measures 712 × 696. Its two queue exits start 64 left of the queue centre and arrive on the centre axes of Billing and Shipping. In Release promotion, the correction loop reaches x = 1112. All diagrams use the same typography at native size.
