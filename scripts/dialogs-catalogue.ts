// Dialog catalogue: every overlay and every purpose of the question, decision,
// pick-list and form dialogs, with its family and the files that use it.
import { FRONTEND, Report, enumVariants, rustFiles, withoutTests } from "./lib.ts";

const sources = rustFiles().map(withoutTests);
const dialogs = sources.find((s) => s.file.endsWith("src/dialogs.rs"))!;

// Families: prompt, decision, pick list, browse list, manager list, message,
// form, viewer, other (ADR 0047, 0065). A purpose not named here takes the
// default of its enum; a variant that appears in no enum below is "unmapped".
const FAMILY_OF_OVERLAY: Record<string, string> = {
  Help: "message",
  Commands: "pick list",
  Input: "prompt",
  Confirm: "decision",
  Choose: "pick list",
  Message: "message",
  Viewer: "viewer",
  Jobs: "other",
  Settings: "manager list",
  Form: "form",
};
const DEFAULT_OF_ENUM: Record<string, string> = {
  InputPurpose: "prompt",
  ConfirmPurpose: "decision",
  ChoosePurpose: "pick list",
  FormPurpose: "form",
  Forget: "decision",
};
const OVERRIDES: Record<string, string> = {
  "ChoosePurpose::SavedMasks": "manager list",
  "ChoosePurpose::AiProviders": "manager list",
  "ChoosePurpose::PluginStore": "manager list",
  "ChoosePurpose::PluginRepos": "manager list",
  "ChoosePurpose::Bookmarks": "manager list",
  "ChoosePurpose::Drives": "manager list",
  "ChoosePurpose::MessageLog": "manager list",
  "ChoosePurpose::SearchResults": "browse list",
  "ChoosePurpose::Plugin": "browse list",
};

interface Row {
  dialog: string;
  family: string;
  declared: string;
  line: number;
  files: string;
  uses: number;
}
const rows: Row[] = [];

const usage = (pattern: RegExp): { files: string[]; uses: number } => {
  const files = new Set<string>();
  let uses = 0;
  for (const s of sources) {
    if (s.file.endsWith("src/dialogs.rs")) continue;
    const n = (s.text.match(pattern) ?? []).length;
    if (n > 0) {
      files.add(s.file.replace(`crates/pnxr-frontend/src/`, ""));
      uses += n;
    }
  }
  return { files: [...files].sort(), uses };
};

for (const v of enumVariants(dialogs, "Overlay")) {
  const u = usage(new RegExp(`Overlay::${v.name}\\b`, "g"));
  rows.push({
    dialog: `Overlay::${v.name}`,
    family: FAMILY_OF_OVERLAY[v.name] ?? "unmapped",
    declared: "dialogs.rs",
    line: v.line,
    files: u.files.join(", "),
    uses: u.uses,
  });
}
for (const [name, family] of Object.entries(DEFAULT_OF_ENUM)) {
  for (const v of enumVariants(dialogs, name)) {
    const key = `${name}::${v.name}`;
    const u = usage(new RegExp(`${name}::${v.name}\\b`, "g"));
    rows.push({
      dialog: key,
      family: OVERRIDES[key] ?? family,
      declared: "dialogs.rs",
      line: v.line,
      files: u.files.join(", "),
      uses: u.uses,
    });
  }
}

const report = new Report(
  "dialogs-catalogue",
  "Dialog catalogue",
  `Every overlay and every purpose of the prompt, decision, pick-list and form dialogs found in \`${FRONTEND.replace(/^.*crates/, "crates")}\`, with its family (ADR 0047 and 0065). "unmapped" means the dialog does not map to any known family: add it to the table in \`dialogs-catalogue.ts\` or fix the dialog.`,
);
const families = [...new Set(rows.map((r) => r.family))].sort();
report.heading("By family");
report.table(
  ["Family", "Dialogs"],
  families.map((f) => [f, rows.filter((r) => r.family === f).length]),
);
report.heading("All dialogs");
report.table(
  ["Dialog", "Family", "Declared", "Used in", "Uses"],
  rows.map((r) => [r.dialog, r.family, `${r.declared}:${r.line}`, r.files || "(unused)", r.uses]),
);
const unmapped = rows.filter((r) => r.family === "unmapped");
const unused = rows.filter((r) => r.uses === 0);
report.heading("Deviations");
report.text("Dialogs with no family:");
report.table(["Dialog"], unmapped.map((r) => [r.dialog]));
report.text("Dialogs never used outside `dialogs.rs`:");
report.table(["Dialog"], unused.map((r) => [r.dialog]));
report.json("dialogs", rows);
report.finish(`${rows.length} dialogs, ${families.length} families, ${unmapped.length} unmapped, ${unused.length} unused`);
