// What the Budget read model left out is named at the top of the view.
import { act, render, screen } from "@testing-library/react";
import { vi } from "vitest";
import { call } from "../core";
import { listen } from "@tauri-apps/api/event";
import { Budget, type PoolRow } from "./Budget";

vi.mock("../core", () => ({ call: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

const ROWS: PoolRow[] = [
  { pool: "chatgpt", pct: 50, pace: 40, delta: 10, verdict: "on-pace", reading_age_min: 10, stale: false, why: "" },
];
const WARNING = { file: "usage/bad.jsonl", reason: "usage/bad.jsonl: did not read" };

beforeEach(() => {
  vi.mocked(call).mockReset();
  vi.mocked(listen).mockReset();
  vi.mocked(listen).mockResolvedValue(() => {});
});

async function show(ok: unknown) {
  vi.mocked(call).mockResolvedValue({ ok } as never);
  const view = render(<Budget />);
  await act(async () => {});
  return view;
}

test("a warning is named in a line at the top of the view", async () => {
  const { container } = await show({ rows: ROWS, claude: null, warnings: [WARNING] });
  const line = screen.getByRole("status");
  expect(line.textContent).toBe("Left out: usage/bad.jsonl");
  expect(screen.getByTitle(WARNING.reason).textContent).toBe(WARNING.file);
  expect(container.firstElementChild).toBe(line);
});

test.each([
  ["empty warnings", { rows: ROWS, claude: null, warnings: [] }],
  ["no warnings key", { rows: ROWS, claude: null }],
  ["a bare list", ROWS],
])("%s shows no line", async (_name, ok) => {
  await show(ok);
  expect(screen.getByRole("group", { name: "chatgpt" })).toBeTruthy();
  expect(screen.queryByRole("status")).toBeNull();
});

test("pushed rows keep the warnings of the last budget_rows answer", async () => {
  await show({ rows: ROWS, claude: null, warnings: [WARNING] });
  const handler = vi.mocked(listen).mock.calls[0][1];
  act(() => {
    handler({ event: "budget-rows", id: 1, payload: [{ ...ROWS[0], pool: "qwen" }] });
  });
  expect(screen.getByRole("group", { name: "qwen" })).toBeTruthy();
  expect(screen.getByRole("status").textContent).toBe("Left out: usage/bad.jsonl");
});
