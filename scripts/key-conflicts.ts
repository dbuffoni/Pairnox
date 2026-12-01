// Key-binding conflicts: (1) in one key handler, the same key matched by more
// than one arm without a guard, so the later arm can never run; (2) across the
// footers of one family, the same key with different words and the same word
// on different keys.
import { Report, keysOf, rustFiles, withoutTests } from "./lib.ts";
import { collectFooters } from "./footer-catalogue.ts";

interface Conflict {
  where: string;
  key: string;
  arms: string;
}

const conflicts: Conflict[] = [];
let handlers = 0;
for (const source of rustFiles().map(withoutTests)) {
  const starts: { name: string; at: number }[] = [];
  source.lines.forEach((line, i) => {
    const m = /\bfn (\w*key\w*)\(/.exec(line);
    if (m) starts.push({ name: m[1], at: i });
  });
  starts.forEach((start, n) => {
    const end = n + 1 < starts.length ? starts[n + 1].at : source.lines.length;
    const body = source.lines.slice(start.at, end);
    handlers++;
    const seen = new Map<string, number[]>();
    // The `match` an arm belongs to: the nearest line above with `match ` and less indent.
    const matchOf = (i: number): number => {
      const indent = body[i].length - body[i].trimStart().length;
      for (let j = i - 1; j >= 0; j--) {
        const here = body[j].length - body[j].trimStart().length;
        if (here < indent && /\bmatch\b/.test(body[j])) return j;
      }
      return -1;
    };
    body.forEach((line, i) => {
      if (!line.includes("=>") || line.trim().startsWith("//")) return;
      const pattern = line.slice(0, line.indexOf("=>"));
      if (/\bif\b/.test(pattern)) return; // guarded: may differ by condition
      const context = body.slice(Math.max(0, i - 2), i + 1).join(" ");
      const group = matchOf(i);
      for (const key of new Set(keysOf(pattern, context))) {
        const id = `${group}:${key}`;
        seen.set(id, [...(seen.get(id) ?? []), start.at + i + 1]);
      }
    });
    for (const [id, lines] of seen) {
      if (lines.length > 1)
        conflicts.push({ where: `${source.file.replace("crates/pnxr-frontend/src/", "")} ${start.name}`, key: id.split(":")[1], arms: lines.join(", ") });
    }
  });
}

const { footers } = collectFooters();
const byFamily = new Map<string, Map<string, Set<string>>>();
const byVerb = new Map<string, Map<string, Set<string>>>();
for (const f of footers) {
  for (const p of f.parts) {
    if (p.key === "(word)" || f.family === "other") continue;
    const k = byFamily.get(f.family) ?? new Map();
    k.set(p.key, (k.get(p.key) ?? new Set()).add(p.verb));
    byFamily.set(f.family, k);
    const v = byVerb.get(f.family) ?? new Map();
    v.set(p.verb, (v.get(p.verb) ?? new Set()).add(p.key));
    byVerb.set(f.family, v);
  }
}
const sameKey: string[][] = [];
const sameVerb: string[][] = [];
for (const [family, keys] of [...byFamily].sort()) {
  for (const [key, verbs] of [...keys].sort()) if (verbs.size > 1) sameKey.push([family, key, [...verbs].sort().join(" / ")]);
}
for (const [family, verbs] of [...byVerb].sort()) {
  for (const [verb, keys] of [...verbs].sort()) if (keys.size > 1) sameVerb.push([family, verb, [...keys].sort().join(" / ")]);
}

const report = new Report(
  "key-conflicts",
  "Key-binding conflicts",
  "Heuristic, by text matching. *In one handler*: a key matched by two arms with no guard (the second can never run). *Across a family*: the same key with different words, or the same word on different keys, in the footers of one family.",
);
report.heading("In one handler");
report.table(["Handler", "Key", "Arms (lines)"], conflicts.map((c) => [c.where, c.key, c.arms]));
report.heading("Same key, different word, within a family");
report.table(["Family", "Key", "Words"], sameKey);
report.heading("Same word, different keys, within a family");
report.table(["Family", "Word", "Keys"], sameVerb);
report.json("handlerConflicts", conflicts);
report.json("sameKey", sameKey);
report.json("sameVerb", sameVerb);
report.finish(`${handlers} handlers, ${conflicts.length} handler conflicts, ${sameKey.length} keys with different words, ${sameVerb.length} words on different keys`);
