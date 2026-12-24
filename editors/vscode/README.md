# trame for Visual Studio Code

[trame](https://github.com/hector-lachambre/trame) compiles text into finished diagrams. This extension supports its
`.trame` files, and comes with the compiler: there is nothing else to install.

## Preview

**trame: Open Preview to the Side** (`Ctrl+K V`, `Cmd+K V` on macOS) shows the diagram next to its source and draws it
again while you type, before you save. When the source has a mistake, the last drawing stays in place, paler.

Drag or scroll to move, pinch or `Ctrl` + scroll to zoom, double-click to fit the panel.

## Editing

- Errors and warnings appear as you type, with the way to fix them.
- Completion proposes the kinds of diagrams, their statements, the options that a statement accepts, the names already
  declared, and the icons, those of AWS included.
- Go to Definition, Find All References and Rename work on the names, and the outline follows the groups.
- Fenced `trame` blocks are highlighted in Markdown files.

## Building

**trame: Build SVG** and **trame: Build SVG and PNG** write the drawing next to its source, with the `.trame.lock` file
that keeps its composition. **trame: Look for a New Composition** ignores that file.

## Settings

| Setting | Meaning |
| --- | --- |
| `trame.buildOnSave` | What to write each time a source is saved: `off` (default), `svg` or `svg and png` |
| `trame.path` | Another `trame` command to use instead of the one of the extension |
