// Footer catalogue: the keys and words each footer shows, in order, as built
// by the builders of hints.rs, plus footer text written outside hints.rs
// (SC-294) and parts that break the footer rule (SC-293).
import { FAMILY_OF_BUILDER, Report, footerParts, lineOf, partProblem, rustFiles, stringLiterals, withoutTests, SEP } from "./lib.ts";

export interface Footer {
  file: string;
  line: number;
  builder: string; // hints builder or "literal"
  family: string;
  parts: { key: string; verb: string }[];
  problems: string[];
}

/** The text between the parenthesis that opens at `open` and its twin. */
function balanced(text: string, open: number): string {
  let depth = 0;
  for (let i = open; i < text.length; i++) {
    if (text[i] === "(") depth++;
    if (text[i] === ")" && --depth === 0) return text.slice(open + 1, i);
  }
  return text.slice(open + 1);
}

export function collectFooters(): { footers: Footer[]; outside: Footer[] } {
  const footers: Footer[] = [];
  const outside: Footer[] = [];
  for (const source of rustFiles().map(withoutTests)) {
    const isHints = source.file.endsWith("src/hints.rs");
    const covered = new Set<number>();
    // Calls of the builders: hints::list("open", &["Delete: remove"], "close")…
    const re = /\b(?:hints::([a-z_]+)|manager::(footer))\s*\(/g;
    let m: RegExpExecArray | null;
    while (!isHints && (m = re.exec(source.text))) {
      const builder = m[2] ? "manager" : m[1];
      const args = balanced(source.text, m.index + m[0].length - 1);
      const line = lineOf(source.text, m.index);
      for (let i = 0; i <= args.split("\n").length; i++) covered.add(line + i);
      // Words the builder adds itself are shown by the builder; here the
      // literals the caller passes (verb, extra keys, Esc word).
      const literals = stringLiterals(args).map((l) => l.value);
      const parts: { key: string; verb: string }[] = [];
      for (const lit of literals) {
        const found = footerParts(lit);
        if (found.length) parts.push(...found);
        else if (!lit.includes("{")) parts.push({ key: "(word)", verb: lit });
      }
      const problems = parts
        .filter((p) => p.key !== "(word)")
        .map((p) => partProblem(p.key, p.verb))
        .filter((p): p is string => p !== null);
      footers.push({ file: source.file, line, builder, family: FAMILY_OF_BUILDER[builder] ?? "unknown builder", parts, problems });
    }
    // Footer text written by hand: a literal made of `Key: verb` parts.
    for (const lit of stringLiterals(source.text)) {
      if (covered.has(lit.line)) continue;
      if (lit.value.includes("\\n")) continue;
      const parts = footerParts(lit.value);
      const looksLikeFooter = lit.value.includes("Esc: ") || (parts.length >= 2 && lit.value.includes(SEP));
      if (!looksLikeFooter) continue;
      const problems = parts.map((p) => partProblem(p.key, p.verb)).filter((p): p is string => p !== null);
      const entry: Footer = { file: source.file, line: lit.line, builder: "literal", family: "other", parts, problems };
      (isHints ? footers : outside).push(entry);
    }
  }
  return { footers, outside };
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const { footers, outside } = collectFooters();
  const report = new Report(
    "footer-catalogue",
    "Footer catalogue",
    "The keys and words each footer shows, in order, as built by `hints.rs`. For a builder call only what the caller passes is listed (the builder adds the main action, `F1: help` and `Esc` itself). *Outside hints.rs* lists footer text written by hand (SC-294); *Rule breaks* the parts that break the footer rule of SC-293.",
  );
  const short = (f: string): string => f.replace("crates/pnxr-frontend/src/", "");
  report.heading("Footers built by hints.rs");
  report.table(
    ["Where", "Builder", "Family", "Parts (key: verb)"],
    footers.map((f) => [`${short(f.file)}:${f.line}`, f.builder, f.family, f.parts.map((p) => (p.key === "(word)" ? p.verb : `${p.key}: ${p.verb}`)).join(" · ")]),
  );
  report.heading("Outside hints.rs");
  report.table(
    ["Where", "Parts (key: verb)"],
    outside.map((f) => [`${short(f.file)}:${f.line}`, f.parts.map((p) => `${p.key}: ${p.verb}`).join(" · ")]),
  );
  const breaks = [...footers, ...outside].filter((f) => f.problems.length);
  report.heading("Rule breaks");
  report.table(
    ["Where", "Problem"],
    breaks.flatMap((f) => f.problems.map((p) => [`${short(f.file)}:${f.line}`, p])),
  );
  const byBuilder = new Map<string, number>();
  for (const f of footers) byBuilder.set(f.builder, (byBuilder.get(f.builder) ?? 0) + 1);
  report.heading("Calls per builder");
  report.table(["Builder", "Calls"], [...byBuilder.entries()].sort().map(([b, n]) => [b, n]));
  report.json("footers", footers);
  report.json("outside", outside);
  report.finish(`${footers.length} footers, ${outside.length} outside hints.rs, ${breaks.reduce((n, f) => n + f.problems.length, 0)} rule breaks`);
}
