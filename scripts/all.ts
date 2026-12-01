// Runs every analysis script, in the order of the cards (catalogues first).
import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
let failed = 0;
for (const script of ["dialogs-catalogue", "footer-catalogue", "key-conflicts", "footer-vs-handlers", "shared-components"]) {
  const run = spawnSync(process.execPath, ["--experimental-strip-types", "--no-warnings", join(here, `${script}.ts`)], { stdio: "inherit" });
  if (run.status !== 0) failed++;
}
process.exit(failed ? 1 : 0);
