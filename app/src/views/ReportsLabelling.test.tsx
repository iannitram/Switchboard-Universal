/// <reference types="vite/client" />
// FD-2, FD-11: threadless labelling costs warnings in the Reports view.
import { act, render, screen, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { call } from "../core";
import { Reports, answerOf, type Report } from "./Reports";

vi.mock("../core", () => ({ call: vi.fn() }));

const REPORT: Report = {
  id: "job-a1", title: "Add the settings screen", project: "owner/app-a", at: null,
  outcome: "passed", failure_mode: null, changed: { pr: null, files: null, lines: null },
  checked: [], not_checked: [], cost: { pool: null, tokens: null, usd: null, seconds: null }, moves: [],
};

beforeEach(() => { vi.mocked(call).mockReset(); });

test("a labelling costs warning shows in the alert while reports still render", async () => {
  vi.mocked(call).mockResolvedValue({
    ok: { reports: [REPORT], warnings: [], labelling: "labelling-costs.jsonl: line 2: bad" },
  } as never);
  render(<Reports />);
  await act(async () => {});
  expect(screen.getByRole("alert").textContent).toContain(
    "Labelling costs not on a chat thread were left out: labelling-costs.jsonl: line 2: bad",
  );
  expect(within(screen.getByRole("region", { name: "Reports" })).getByRole("group", { name: "Add the settings screen" })).toBeTruthy();
});

test("no labelling warning and no thread warnings means no alert", async () => {
  vi.mocked(call).mockResolvedValue({ ok: { reports: [REPORT], warnings: [] } } as never);
  render(<Reports />);
  await act(async () => {});
  expect(screen.queryByRole("alert")).toBeNull();
});

test("answerOf keeps the bare list shape unchanged", () => {
  expect(answerOf([REPORT])).toEqual({ reports: [REPORT], warnings: [] });
});
