# Analysis scripts

TypeScript scripts that read the Rust source as text and write reports to
`scripts/output/` (Markdown for people, JSON for further processing). Run them
before and during a refactoring to see what is already uniform and what is
not. They are not part of the shipped app, the agent or the plugin API.

Needs Node 22.6 or later. No dependencies and no build: Node strips the types
itself.

```sh
cd scripts
npm run all          # every script
npm run dialogs      # or one of: footers, conflicts, handlers, components
```

Re-running without code changes gives identical files. Each report ends with
a **Summary** line (counts, number of deviations): compare two runs by
comparing that line.

The generated files are git-ignored (only `output/.gitkeep` is kept); quote
them in cards or the project analysis when needed.

## The reports

| Report | What it lists |
| --- | --- |
| `dialogs-catalogue` | Every overlay and every purpose of the prompt, decision, pick-list and form dialogs, its family (prompt, decision, pick list, browse list, manager list, message, form, viewer, other) and the files that use it. A dialog with no family shows as `unmapped`. |
| `footer-catalogue` | The keys and words of each footer built by `hints.rs`, in order; footer text written outside `hints.rs` (SC-294); parts that break the footer rule (SC-293). |
| `key-conflicts` | The same key matched twice without a guard in one handler; across one family, the same key with different words or the same word on different keys. |
| `footer-vs-handlers` | A key a footer shows that no handler matches; a key a handler matches that no footer shows. |
| `shared-components` | The drawing code (terminal `draw_*` and the Qt `Component`s) that draws its own frame, key row or list instead of the shared ones. |

The scripts use plain text matching, so every report is a list of places to
look at, not a proof. If the handler or shared-component scripts prove too
unreliable that way, switch those two to a Rust parser.

## Adding a script

1. Create `my-report.ts` here. Import what you need from `lib.ts`
   (`rustFiles`, `withoutTests`, `enumVariants`, `stringLiterals`, `Report`…).
   Use only erasable TypeScript (types and interfaces; no `enum`, no
   constructor parameter properties), because Node strips types without
   compiling.
2. Build the report with `new Report("my-report", title, intro)`, add
   headings and tables, and end with `report.finish("N things, M deviations")`.
   Keep the output free of dates and absolute paths so runs can be compared.
3. Add it to `all.ts` and as an entry of `scripts` in `package.json`.
4. Add a row to the table above.

`dialogs-catalogue.ts` has the table of families: add a new dialog there when
a new overlay or purpose is added, or it will show as `unmapped`.
