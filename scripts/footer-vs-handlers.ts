// Footer vs handler mismatch: a key a footer shows that no handler matches,
// and a key a handler matches that no footer mentions. Text matching only:
// read the lists as candidates to check, not as proven bugs.
import { Report, keysOf, normaliseKey, rustFiles, withoutTests } from "./lib.ts";
import { collectFooters } from "./footer-catalogue.ts";

// Keys every dialog has or that are shown as a group; a footer need not name them.
const GROUPS = new Set(["Up", "Down", "Left", "Right", "PageUp", "PageDown", "Home", "End", "Enter", "Esc", "Tab", "BackTab", "Backspace", "Space"]);
const ALIASES: Record<string, string> = { Del: "Delete", "Shift+Tab": "BackTab", "PgUp": "PageUp", "PgDn": "PageDown" };
const GROUP_WORDS = /^(Arrows|Type|PgUp\/PgDn|\+\/-|Left\/Right|Up\/Down|Ctrl\+PgUp\/PgDn|Alt\+\w+\/\w+)$/;

const files = rustFiles().map(withoutTests);
const short = (f: string): string => f.replace("crates/pnxr-frontend/src/", "");

// Keys the handlers match, by file and line (arms and `if` conditions).
const handled = new Map<string, { file: string; line: number }[]>();
const perFile = new Map<string, Set<string>>();
for (const source of files) {
  source.lines.forEach((line, i) => {
    if (line.trim().startsWith("//") || !line.includes("Key::")) return;
    const context = source.lines.slice(Math.max(0, i - 2), i + 1).join(" ");
    for (const key of keysOf(line, context)) {
      handled.set(key, [...(handled.get(key) ?? []), { file: short(source.file), line: i + 1 }]);
      perFile.set(short(source.file), (perFile.get(short(source.file)) ?? new Set()).add(key));
    }
  });
  // Keys given as chord text ("Ctrl+S", "F7") count too.
  for (const m of source.text.matchAll(/"((?:Ctrl\+|Shift\+|Alt\+)*(?:F\d+|[A-Za-z]))"/g)) {
    const key = normaliseKey(m[1]);
    if (/^(Ctrl|Alt|Shift)\+|^F\d+$/.test(key)) handled.set(key, [...(handled.get(key) ?? []), { file: short(source.file), line: 0 }]);
  }
}

// Keys the footers show: the builders' literals plus every `Key: verb` literal.
const { footers, outside } = collectFooters();
const shown = new Map<string, string[]>();
const KEYLIKE = /^(F\d+|(Ctrl|Alt|Shift)\+.+|Delete|Del|Backspace|Insert|Space|Tab|[a-z0-9+\-])$/;
const add = (key: string, where: string): void => {
  if (GROUP_WORDS.test(key) || key === "(word)" || !KEYLIKE.test(key)) return;
  const name = ALIASES[key] ?? normaliseKey(key);
  shown.set(name, [...(shown.get(name) ?? []), where]);
};
for (const f of [...footers, ...outside]) for (const p of f.parts) add(p.key, `${short(f.file)}:${f.line}`);
for (const source of files) {
  source.lines.forEach((line, i) => {
    const m = /"((?:Ctrl\+|Shift\+|Alt\+)*(?:F\d+|[A-Za-z]+|[A-Za-z]\/[A-Za-z]+)): [a-z][^"]{0,40}"/.exec(line);
    if (m) add(m[1], `${short(source.file)}:${i + 1}`);
  });
}

const notHandled = [...shown]
  .filter(([key]) => !handled.has(key) && !handled.has(key.replace(/^Shift\+(?=[A-Z][a-z])/, "")) && !GROUPS.has(key))
  .map(([key, where]) => [key, [...new Set(where)].slice(0, 4).join(", ")]);

// A handler key (not a group key) that appears in no footer anywhere.
const notShown: string[][] = [];
for (const [file, keys] of [...perFile].sort()) {
  if (!/(keys?|_screen|saved_masks|palette|plugin_store|ai_providers|ai_helper|mask_form|properties|message_log|fkeys|features|diskwork)\.rs$|^app\.rs$/.test(file)) continue;
  const lone = [...keys].filter((k) => !GROUPS.has(k) && !shown.has(k));
  if (lone.length) notShown.push([file, lone.sort().join(", ")]);
}

const report = new Report(
  "footer-vs-handlers",
  "Footer vs handler mismatch",
  "Heuristic, by text matching. *Shown but not handled*: a key in a footer that no `Key::…` match or chord text in the frontend names. *Handled but not shown*: keys a handler file matches that no footer shows (navigation keys and the keys every dialog has are left out). Check each line by hand before changing code.",
);
report.heading("Shown in a footer, handled nowhere");
report.table(["Key", "Shown at"], notHandled);
report.heading("Handled, shown in no footer");
report.table(["File", "Keys"], notShown);
report.json("shownNotHandled", notHandled);
report.json("handledNotShown", notShown);
report.finish(`${shown.size} keys shown, ${handled.size} keys handled, ${notHandled.length} shown but not handled, ${notShown.length} files with keys shown nowhere`);
