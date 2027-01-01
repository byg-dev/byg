// Runs the page's samples through the real compiler. Fails if the output on the
// page differs from what `byg` prints. Use --write to record new output.
//   BYG=/path/to/byg node scripts/check-samples.mjs [--write]
import { spawnSync } from "node:child_process";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const target = path.join(root, "src/content/samples.json");
const byg = process.env.BYG ?? "byg";

// Byg writes its cache beside the source, so run on a copy.
const work = mkdtempSync(path.join(tmpdir(), "byg-samples-"));

function run(dir, args, expectedExit) {
  const result = spawnSync(byg, args, { cwd: path.join(work, dir), encoding: "utf8" });
  if (result.error) throw result.error;
  if (result.status !== expectedExit) {
    throw new Error(`byg ${args.join(" ")} exited ${result.status}, expected ${expectedExit}\n${result.stdout}${result.stderr}`);
  }
  return `${result.stdout}${result.stderr}`.trim();
}

try {
  cpSync(path.join(root, "samples"), work, { recursive: true });
  run("tickets", ["lint", "tickets.byg"], 0);
  run("tickets", ["test", "tickets.byg", "--native"], 0);

  const source = readFileSync(path.join(work, "tickets/tickets.byg"), "utf8");
  const hold = source.split("\n\n").find((block) => block.startsWith("function hold("));
  const names = [...source.matchAll(/^function (\w+)/gm)].map((match) => match[1]);
  const { answer } = JSON.parse(
    run("tickets", ["inspect", "affected", "hold", "tickets.byg", "--json"], 0),
  ).result;

  const json = JSON.parse(run("broken", ["check", "tickets.byg", "--json"], 1));
  const brokenLines = readFileSync(path.join(work, "broken/tickets.byg"), "utf8").split("\n");

  const samples = {
    hold,
    affected: {
      tests: answer.tests,
      others: Object.keys(answer.paths).filter((n) => n !== "hold" && !answer.tests.includes(n)),
      unaffected: names.filter((name) => !(name in answer.paths)),
    },
    error: {
      line: json.diagnostics[0].line,
      // The line above and below, so the mistake is seen in context.
      context: brokenLines.slice(json.diagnostics[0].line - 2, json.diagnostics[0].line + 1),
      terminal: run("broken", ["check", "tickets.byg"], 1),
      json: JSON.stringify(json.diagnostics, null, 2),
    },
  };
  const expected = `${JSON.stringify(samples, null, 2)}\n`;

  if (process.argv.includes("--write")) {
    writeFileSync(target, expected);
    console.log("Recorded src/content/samples.json");
  } else if (readFileSync(target, "utf8") !== expected) {
    console.error("src/content/samples.json differs from the compiler's output. Run with --write.");
    process.exitCode = 1;
  } else {
    console.log("Samples match the compiler's output.");
  }
} finally {
  rmSync(work, { recursive: true, force: true });
}
