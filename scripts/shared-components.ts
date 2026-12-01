// Shared-component usage: the dialogs that draw their own frame, list or key
// row instead of the shared ones (and so are not covered by hints::check).
// Hardest with plain text matching, so it measures the drawing code only:
// the terminal drawing functions of ui.rs and the dialog components of the
// Qt window (gui/qml/DialogView.qml).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { ROOT, Report } from "./lib.ts";

/** Every `fn name` of a Rust file with its body (until the next top-level item). */
function rustFns(text: string): { name: string; line: number; body: string }[] {
  const out: { name: string; line: number; body: string }[] = [];
  const starts = [...text.matchAll(/^(?:pub )?fn (\w+)/gm)];
  starts.forEach((m, i) => {
    const end = i + 1 < starts.length ? starts[i + 1].index! : text.length;
    out.push({ name: m[1], line: text.slice(0, m.index!).split("\n").length, body: text.slice(m.index!, end) });
  });
  return out;
}

const ui = readFileSync(join(ROOT, "crates/pnxr-tui/src/ui.rs"), "utf8");
const terminal = rustFns(ui)
  .filter((f) => /^draw_/.test(f.name) && !["draw_panel", "draw_logo", "draw_status", "draw_key_bar", "draw_transfers", "draw_quick_view", "draw_text", "draw_control", "draw_content", "draw_image", "draw_box", "draw_box_fixed"].includes(f.name))
  .map((f) => {
    const sharedFrame = /\bdraw_box(?:_fixed)?\(/.test(f.body);
    const ownFrame = /Block::bordered\(\)/.test(f.body);
    const sharedHint = /shrink_hint|wrap_keys|first_keys|hint\b/.test(f.body);
    const ownList = /ListState|highlight\(\)/.test(f.body) || /scrolled_rows/.test(f.body);
    const frame = sharedFrame ? "shared" : ownFrame ? "own" : "none";
    const problems: string[] = [];
    if (frame === "own") problems.push("draws its own frame");
    if (!sharedHint) problems.push("no key row from hints");
    return { name: f.name, line: f.line, frame, sharedHint, ownList, problems };
  });

const qml = readFileSync(join(ROOT, "gui/qml/DialogView.qml"), "utf8");
const blocks = [...qml.matchAll(/^    Component \{\n\s+id: (\w+)\n([\s\S]*?)(?=^    (?:Component|component|\/\/) |\n\}\s*$)/gm)];
const components = blocks.map((m) => {
  const body = m[2];
  const line = qml.slice(0, m.index!).split("\n").length;
  const box = /^\s+Box \{/m.test(body);
  const hint = /hint:/.test(body);
  const sharedList = /CursorList|KeyScroll|Lines \{/.test(body);
  const ownList = /ListView \{|Repeater \{/.test(body) && !sharedList;
  const problems: string[] = [];
  if (!box) problems.push("does not use Box");
  if (!hint) problems.push("sets no hint");
  if (ownList) problems.push("own list (not CursorList)");
  return { name: m[1], line, box, hint, sharedList, ownList, problems };
});

const report = new Report(
  "shared-components",
  "Shared-component usage",
  "Which dialog drawing code uses the shared frame, key row and list, and which draws its own. Terminal: the `draw_*` functions of `crates/pnxr-tui/src/ui.rs` (shared frame = `draw_box`). Window: the `Component`s of `gui/qml/DialogView.qml` (shared frame = `Box`, shared lists = `CursorList`, `KeyScroll`, `Lines`). Text matching only: read a deviation as a place to look.",
);
report.heading("Terminal (ui.rs)");
report.table(
  ["Function", "Line", "Frame", "Key row from hints", "Own list code", "Deviations"],
  terminal.map((t) => [t.name, t.line, t.frame, t.sharedHint ? "yes" : "no", t.ownList ? "yes" : "no", t.problems.join("; ") || "-"]),
);
report.heading("Window (DialogView.qml)");
report.table(
  ["Component", "Line", "Box", "Hint", "Shared list", "Own list", "Deviations"],
  components.map((c) => [c.name, c.line, c.box ? "yes" : "no", c.hint ? "yes" : "no", c.sharedList ? "yes" : "no", c.ownList ? "yes" : "no", c.problems.join("; ") || "-"]),
);
const deviations = [...terminal, ...components].filter((x) => x.problems.length).length;
report.json("terminal", terminal);
report.json("window", components);
report.finish(`${terminal.length} terminal functions, ${components.length} window components, ${deviations} with deviations`);
