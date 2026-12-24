// What the fleet errors read left out is named directly above the error banner.
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { App } from "./App";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const mockInvoke = vi.mocked(invoke);

const ROW = { command: ["fleet", "budget"], exit_code: 2, stderr: "boom" };
const WARNING = { file: "data/fleet-errors.jsonl", reason: "1 line(s) did not read" };

beforeEach(() => {
  mockInvoke.mockReset();
});

// Each `fleet_errors` call takes the next answer; the last one stays.
async function open(...answers: unknown[]) {
  mockInvoke.mockImplementation(async (cmd: string) => {
    if (cmd !== "fleet_errors") return [];
    return answers.length > 1 ? answers.shift() : answers[0];
  });
  render(<App />);
  await act(async () => {});
}

test("a warning is named in a line directly above the error banner", async () => {
  await open({ errors: [ROW], warnings: [WARNING] });
  const line = screen.getByRole("status");
  expect(line.textContent).toBe("Left out: data/fleet-errors.jsonl");
  expect(screen.getByTitle(WARNING.reason).textContent).toBe(WARNING.file);
  expect(line.nextElementSibling).toBe(screen.getByRole("alert", { name: "Errors" }));
});

test.each([
  ["empty warnings", { errors: [ROW], warnings: [] }],
  ["a bare list", [ROW]],
])("%s shows the banner and no line", async (_name, answer) => {
  await open(answer);
  expect(screen.getByRole("alert", { name: "Errors" })).toBeTruthy();
  expect(screen.queryByRole("status")).toBeNull();
});

test("the line goes when a later read has no warnings", async () => {
  await open({ errors: [], warnings: [WARNING] }, { errors: [], warnings: [] });
  expect(screen.getByRole("status")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Budget" }));
  await act(async () => {});
  expect(screen.queryByRole("status")).toBeNull();
});
