#!/usr/bin/env node
/**
 * Regenerates the tables in docs/BACKEND_INTEGRATION_MATRIX.md from the
 * capability register (apps/studio/src/lib/services/capabilities.ts).
 *
 *   pnpm gen:matrix            rewrite the generated blocks
 *   pnpm gen:matrix --check    exit 1 if the file is out of date
 *
 * Only the text between the `BEGIN:generated` and `END:generated` markers is
 * replaced; the prose around them (verification log, known gaps) is written
 * by hand. Needs Node 22.18+ (TypeScript type stripping, on by default).
 */
import { readFile, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const doc = join(root, "docs/BACKEND_INTEGRATION_MATRIX.md");
const { CAPABILITIES, ENGINE_LABEL, MATURITY_LABEL } = await import(join(root, "apps/studio/src/lib/services/capabilities.ts"));

const MEANING = {
  live: "Real engine output in live mode, through the control API (`intelos api`) or the CLI bridge. See below for what has been verified against a real workspace and what has not.",
  bridge: "The engine produces it only through its CLI or files. Where the Studio reads it, it does so through its server bridge; otherwise live mode shows *unavailable*.",
  experimental: "Implemented in the engine and labelled experimental there.",
  "design-only": "Designed in the Studio; nothing implements it. Demo mode shows labelled illustrative data; live mode shows *unavailable*.",
  "review-gated": "AegisQ gateway, signed ledger and vault. Designed and blocked on independent human review (P0a, P0b, G-CRYPTO). Not operational and never presented as a protection.",
};
const ENGINE_HEADING = { intelos: "Intelligence OS", computemesh: "ComputeMesh", neuralsurgeon: "NeuralSurgeon", codeproof: "CodeProof", aegisq: "AegisQ" };
const cell = (s) => (s ?? "").replaceAll("|", "\\|");

const engines = Object.keys(ENGINE_LABEL);
const summary = [
  `${CAPABILITIES.length} capabilities across ${engines.length === 5 ? "five" : engines.length} engines:`,
  "",
  "| Maturity | Count | Meaning |",
  "|---|---|---|",
  ...Object.keys(MATURITY_LABEL).map((m) => `| ${MATURITY_LABEL[m]} | ${CAPABILITIES.filter((c) => c.maturity === m).length} | ${MEANING[m]} |`),
].join("\n");

const byEngine = engines
  .map((e) =>
    [
      `### ${ENGINE_HEADING[e] ?? ENGINE_LABEL[e]}`,
      "",
      "| Capability | Maturity | Route | Source in live mode | Blocked by |",
      "|---|---|---|---|---|",
      ...CAPABILITIES.filter((c) => c.engine === e).map((c) => `| ${cell(c.label)} | ${MATURITY_LABEL[c.maturity]} | \`${c.route}\` | ${cell(c.basis)} | ${cell(c.blockedBy)} |`),
    ].join("\n"),
  )
  .join("\n\n");

function replaceBlock(text, name, body) {
  const begin = `<!-- BEGIN:generated ${name} -->`;
  const end = `<!-- END:generated ${name} -->`;
  const i = text.indexOf(begin);
  const j = text.indexOf(end);
  if (i < 0 || j < i) throw new Error(`missing ${begin} … ${end} markers in ${doc}`);
  return `${text.slice(0, i + begin.length)}\n${body}\n${text.slice(j)}`;
}

const before = await readFile(doc, "utf8");
const after = replaceBlock(replaceBlock(before, "summary", summary), "by-engine", byEngine);
if (process.argv.includes("--check")) {
  if (after !== before) {
    console.error("docs/BACKEND_INTEGRATION_MATRIX.md is out of date: run `pnpm gen:matrix`.");
    process.exit(1);
  }
  console.log("integration matrix is up to date");
} else {
  await writeFile(doc, after);
  console.log(`wrote ${CAPABILITIES.length} capabilities to docs/BACKEND_INTEGRATION_MATRIX.md`);
}
