// The warning line names a left-out file, and says in full what a read stopped at a cap left out.
import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { isCapWarning, WarningLine } from "./WarningLine";

const FILE = { file: "/d/snapshot/o__b.json", reason: "parse: /d/snapshot/o__b.json: bad" };
const ISSUES = { file: "o/a", reason: "o/a: the read stopped at 1000 issues; the rest is not shown" };
const PULLS = { file: "o/a", reason: "o/a: the read stopped at 50 pull requests; the rest is not shown" };

test("a file is named after Left out, with its reason as the title", () => {
  render(<WarningLine warnings={[FILE]} />);
  expect(screen.getByRole("status").textContent).toBe("Left out: /d/snapshot/o__b.json");
  expect(screen.getByTitle(FILE.reason).textContent).toBe(FILE.file);
});

test("a cap warning is shown as its reason, not as a repo left out", () => {
  render(<WarningLine warnings={[ISSUES, PULLS]} />);
  expect(screen.getByRole("status").textContent).toBe(`${ISSUES.reason}. ${PULLS.reason}`);
});

test("files come first, then each cap's reason", () => {
  render(<WarningLine warnings={[FILE, ISSUES]} />);
  expect(screen.getByRole("status").textContent).toBe(`Left out: ${FILE.file}. ${ISSUES.reason}`);
});

test("no warning renders nothing", () => {
  const { container } = render(<WarningLine warnings={[]} />);
  expect(container.firstChild).toBeNull();
});

test("only a reason built for a cap is a cap warning", () => {
  expect(isCapWarning(ISSUES)).toBe(true);
  expect(isCapWarning(FILE)).toBe(false);
  expect(isCapWarning({ file: "/d/x.json", reason: "parse: /d/x.json: the rest is not shown" })).toBe(false);
  expect(isCapWarning({ file: "o/a", reason: "o/a: denied; the rest is not shown" })).toBe(false);
});
