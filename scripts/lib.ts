// Shared helpers of the analysis scripts (SC-301). Plain text matching on the
// Rust source: no build needed, no dependencies. Run with Node 22.6 or later.
import { readdirSync, readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

export const HERE = dirname(fileURLToPath(import.meta.url));
export const ROOT = join(HERE, "..");
export const FRONTEND = join(ROOT, "crates", "pnxr-frontend", "src");
export const OUTPUT = join(HERE, "output");

export interface Source {
  file: string; // relative to the repository root
  text: string;
  lines: string[];
}

/** Every .rs file under `dir`, sorted, so two runs give the same output. */
export function rustFiles(dir: string = FRONTEND): Source[] {
  const found: string[] = [];
  const walk = (d: string): void => {
    for (const entry of readdirSync(d, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
      const path = join(d, entry.name);
      if (entry.isDirectory()) walk(path);
      else if (entry.name.endsWith(".rs")) found.push(path);
    }
  };
  walk(dir);
  return found.map((path) => {
    const text = readFileSync(path, "utf8");
    return { file: relative(ROOT, path).split("\\").join("/"), text, lines: text.split("\n") };
  });
}

/** The code of a file without its `#[cfg(test)]` module (tests are not dialogs). */
export function withoutTests(source: Source): Source {
  const at = source.text.indexOf("#[cfg(test)]");
  if (at < 0) return source;
  const text = source.text.slice(0, at);
  return { file: source.file, text, lines: text.split("\n") };
}

export function lineOf(text: string, index: number): number {
  let n = 1;
  for (let i = 0; i < index; i++) if (text.charCodeAt(i) === 10) n++;
  return n;
}

/** The variant names of `pub enum <name>` in `source` (top level variants only). */
export function enumVariants(source: Source, name: string): { name: string; line: number }[] {
  const start = source.text.search(new RegExp(`pub enum ${name}\\b`));
  if (start < 0) return [];
  const open = source.text.indexOf("{", start);
  let depth = 0;
  let end = open;
  for (let i = open; i < source.text.length; i++) {
    const c = source.text[i];
    if (c === "{" || c === "(") depth++;
    if (c === "}" || c === ")") depth--;
    if (depth === 0) {
      end = i;
      break;
    }
  }
  const out: { name: string; line: number }[] = [];
  let level = 0;
  let offset = open;
  for (const part of source.text.slice(open, end + 1).split("\n")) {
    const trimmed = part.trim();
    const m = /^([A-Z][A-Za-z0-9]*)\b/.exec(trimmed);
    if (level === 1 && m && !trimmed.startsWith("//")) out.push({ name: m[1], line: lineOf(source.text, offset) });
    for (const c of part) {
      if (c === "{" || c === "(") level++;
      if (c === "}" || c === ")") level--;
    }
    offset += part.length + 1;
  }
  return out;
}

/** Rust string literals (plain, one line) of `text` with their line numbers. */
export function stringLiterals(text: string): { value: string; line: number }[] {
  const out: { value: string; line: number }[] = [];
  const re = /"((?:[^"\\\n]|\\.)*)"/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text))) {
    const value = m[1].replace(/\\"/g, '"').replace(/\\\\/g, "\\");
    out.push({ value, line: lineOf(text, m.index) });
  }
  return out;
}

export const SEP = "    ";

/** A report: Markdown for people, JSON for further processing. */
export class Report {
  private md: string[] = [];
  private data: Record<string, unknown> = {};
  private name: string;
  constructor(name: string, title: string, intro: string) {
    this.name = name;
    this.md.push(`# ${title}`, "", intro, "");
  }
  heading(text: string): void {
    this.md.push(`## ${text}`, "");
  }
  text(...lines: string[]): void {
    this.md.push(...lines, "");
  }
  table(head: string[], rows: (string | number)[][]): void {
    if (rows.length === 0) return this.text("_none_");
    const cell = (v: string | number): string => String(v).replace(/\|/g, "\\|").replace(/\n/g, " ");
    this.md.push(`| ${head.join(" | ")} |`, `| ${head.map(() => "---").join(" | ")} |`);
    for (const row of rows) this.md.push(`| ${row.map(cell).join(" | ")} |`);
    this.md.push("");
  }
  json(key: string, value: unknown): void {
    this.data[key] = value;
  }
  /** Writes both files; the summary line ends the Markdown (no dates, so two runs match). */
  finish(summary: string): void {
    mkdirSync(OUTPUT, { recursive: true });
    this.md.push(`**Summary:** ${summary}`, "");
    writeFileSync(join(OUTPUT, `${this.name}.md`), this.md.join("\n"));
    writeFileSync(join(OUTPUT, `${this.name}.json`), JSON.stringify({ ...this.data, summary }, null, 2) + "\n");
    console.log(`${this.name}: ${summary}`);
  }
}

// The dialog families of ADR 0047/0065 and the builder of hints.rs for each.
export const FAMILY_OF_BUILDER: Record<string, string> = {
  prompt: "prompt",
  question: "prompt",
  form: "form",
  confirm: "decision",
  pick: "pick list",
  browse: "browse list",
  manager: "manager list",
  results: "results",
  message: "message",
  list: "list (generic)",
  keys: "other",
  status: "other",
  with_back: "other",
  with_scroll: "other",
  fit: "other",
};

/** A key as the footer writes it, with the modifiers in one order. */
export function normaliseKey(key: string): string {
  return key
    .split("+")
    .map((p) => (p.length === 1 ? p : p.charAt(0).toUpperCase() + p.slice(1)))
    .join("+");
}

/** `Key: verb` parts of a footer literal. */
export function footerParts(literal: string): { key: string; verb: string }[] {
  const out: { key: string; verb: string }[] = [];
  for (const part of literal.split(SEP)) {
    const m = /^([A-Za-z0-9+\/,.\-]+): (.+)$/.exec(part.trim());
    if (m) out.push({ key: m[1], verb: m[2] });
  }
  return out;
}

/** The rule of hints::check, applied to one `Key: verb` part. */
export function partProblem(key: string, verb: string): string | null {
  if (["Del", "Backsp", "Escape", "Return", "PageUp", "PgDown", "PgUp "].includes(key)) return `key name ${key}`;
  const first = verb.charAt(0);
  if (first !== first.toLowerCase() && first === first.toUpperCase() && /[A-Z]/.test(first) && !/^(OK|AI)/.test(verb))
    return `verb "${verb}" is not lower case`;
  return null;
}

const NAMED = "Delete|Enter|Esc|Tab|BackTab|Backspace|Up|Down|Left|Right|PageUp|PageDown|Home|End|Space";

/** The keys an arm or condition names, in the footer's spelling. */
export function keysOf(text: string, context: string): string[] {
  const keys: string[] = [];
  const ctrl = /ctrl/.test(context);
  for (const m of text.matchAll(/Key::F\((\d+)\)/g)) keys.push(`F${m[1]}`);
  for (const m of text.matchAll(new RegExp(`Key::(${NAMED})\\b`, "g"))) keys.push(m[1]);
  for (const m of text.matchAll(/Key::Char\('(.)'\)/g)) keys.push(ctrl ? `Ctrl+${m[1].toUpperCase()}` : m[1]);
  return keys;
}

