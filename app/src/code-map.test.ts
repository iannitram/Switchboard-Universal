/// <reference types="vite/client" />
// Locked tests (R28): the structure of docs/code-map.md for the React face. Written under the owner ruling of 2026-11-26; a builder edits this file only where an issue names the edit under an owner ruling.
import { expect, test } from "vitest";
import codeMap from "../../docs/code-map.md?raw";

const PREFIX = "app/src/";
const FILES = Object.keys(import.meta.glob("./**/*"));

type Line = { n: number; text: string; spans: string[] };

// R2: fence lines and fenced lines are skipped. R3: spans lie between pairs of backticks.
function readLines(map: string): Line[] {
  const lines: Line[] = [];
  let fenced = false;
  map.replace(/\r\n/g, "\n").split("\n").forEach((text, i) => {
    if (text.startsWith("```")) {
      fenced = !fenced;
      return;
    }
    if (fenced) return;
    const parts = text.split("`");
    const spans = parts.filter((_, p) => p % 2 === 1 && p < parts.length - 1);
    lines.push({ n: i + 1, text, spans });
  });
  return lines;
}

// R4: a tree span starts with the tree prefix.
const isTreeSpan = (span: string) => span.startsWith(PREFIX);

// R5: an entry line starts with a backtick and its first span is a tree span.
const isEntry = (line: Line) => line.text.startsWith("`") && line.spans.length > 0 && isTreeSpan(line.spans[0]);

// R6: the first whole word `present` or `planned` on the line.
const lineStatus = (text: string) => /(?<![A-Za-z0-9_])(present|planned)(?![A-Za-z0-9_])/.exec(text)?.[1];

function onDisk(path: string): boolean {
  const key = `./${path.slice(PREFIX.length)}`;
  return path.endsWith("/") ? FILES.some((f) => f.startsWith(key)) : FILES.includes(key);
}

test("every face path in the code map is on disk", () => {
  let found = 0;
  const missing: string[] = [];
  for (const line of readLines(codeMap)) {
    const paths = line.spans.filter(isTreeSpan);
    found += paths.length;
    if (lineStatus(line.text) === "planned") continue;
    for (const path of paths) if (!onDisk(path)) missing.push(`line ${line.n}: ${path}`);
  }
  expect(found).toBeGreaterThan(0);
  expect(missing, `not on disk:\n${missing.join("\n")}`).toEqual([]);
});

test("every face entry has a valid status", () => {
  const entries = readLines(codeMap).filter(isEntry);
  expect(entries.length).toBeGreaterThan(0);
  const bad = entries
    .filter((line) => !line.text.split(" \u00B7 ").slice(1).some((f) => /^(present|planned)(?![A-Za-z0-9_])/.test(f)))
    .map((line) => `line ${line.n}: ${line.spans[0]}`);
  expect(bad, `no valid status:\n${bad.join("\n")}`).toEqual([]);
});

// A `.rs`, `.ts`, `.tsx` or `.css` file that is not a test file.
const isSourceFile = (path: string) => /\.(rs|ts|tsx|css)$/.test(path) && !/(_tests\.rs|\.test\.tsx?)$/.test(path);

// The source files among `files` that no map line starts with.
function unlistedFiles(map: string, files: string[]): string[] {
  const lines = map.replace(/\r\n/g, "\n").split("\n");
  return files.filter((file) => isSourceFile(file) && !lines.some((line) => line.startsWith(`\`${file}\``)));
}

test("every face source file has a code map line", () => {
  const files = FILES.map((key) => `${PREFIX}${key.slice("./".length)}`);
  expect(files.filter(isSourceFile).length).toBeGreaterThan(0);
  const unlisted = unlistedFiles(codeMap, files);
  expect(
    unlisted,
    `no line in docs/code-map.md for these files; for each add a line \`path\` \u00B7 status \u00B7 one sentence:\n${unlisted.join("\n")}`,
  ).toEqual([]);
});

test("the every-file check bites", () => {
  const map = [
    "`app/src/listed.ts` \u00B7 present \u00B7 beside `app/src/later.ts`.",
    "`app/src/dir/` \u00B7 present \u00B7 a directory.",
    "`app/src/soon.ts` \u00B7 planned \u00B7 not written.",
  ].join("\r\n");
  const files = ["listed.ts", "missing.ts", "missing.css", "later.ts", "dir/inside.tsx", "x_tests.rs", "x.test.ts", "x.test.tsx", "OFL.txt"];
  expect(unlistedFiles(map, files.map((name) => `app/src/${name}`))).toEqual(
    ["missing.ts", "missing.css", "later.ts", "dir/inside.tsx"].map((name) => `app/src/${name}`),
  );
});
