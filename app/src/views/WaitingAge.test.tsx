/// <reference types="vite/client" />
// GH-1 (#566): the Waiting on you view shows the snapshot's age and its Refresh button reads
// now: `refresh_all`, then `waiting` again. It re-reads on each `snapshot` event.
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { vi } from "vitest";
import { Waiting } from "./Waiting";

const { call, listen, unlisten } = vi.hoisted(() => ({ call: vi.fn(), listen: vi.fn(), unlisten: vi.fn() }));
vi.mock("../core", () => ({ call }));
vi.mock("@tauri-apps/api/event", () => ({ listen }));

const ITEM = {
  what: "owner/repo#7: Needs me",
  why: "Labelled needs-ian.",
  source: { NeedsMe: { repo: "owner/repo", number: 7 } },
  link: "https://github.com/owner/repo/issues/7",
  action: "Open issue",
  since: 1_800_000_000,
};

// `waiting` answers each of `answers` in turn (the last one again after that); `refresh_all`
// answers `refresh`, or runs it when it is a function.
function answer(answers: unknown[], refresh: unknown = { ok: ["owner/repo"] }) {
  let n = 0;
  call.mockImplementation(async (command: string) => {
    if (command === "waiting") {
      const a = answers[Math.min(n, answers.length - 1)];
      n += 1;
      return { ok: a };
    }
    if (command === "refresh_all") return typeof refresh === "function" ? refresh() : refresh;
    return { error: { command, lines: ["not mocked"] } };
  });
}

const waitingCalls = () => call.mock.calls.filter((c) => c[0] === "waiting").length;

beforeEach(() => {
  call.mockReset();
  listen.mockReset();
  unlisten.mockReset();
  listen.mockResolvedValue(unlisten);
});

test("the view shows the snapshot's age from the answer", async () => {
  answer([{ items: [ITEM], warnings: [], ageMinutes: 12 }]);
  render(<Waiting />);
  expect(await screen.findByText("snapshot 12 min old")).toBeTruthy();
  expect(screen.getByText("owner/repo#7: Needs me")).toBeTruthy();
});

test("a bare list or a null age shows no age line", async () => {
  answer([[ITEM]]);
  const { unmount } = render(<Waiting />);
  await screen.findByText("owner/repo#7: Needs me");
  expect(screen.queryByText(/min old/)).toBeNull();
  unmount();

  answer([{ items: [ITEM], warnings: [], ageMinutes: null }]);
  render(<Waiting />);
  await screen.findByText("owner/repo#7: Needs me");
  expect(screen.queryByText(/min old/)).toBeNull();
});

test("Refresh calls refresh_all with no arguments, then waiting again, and shows the new age", async () => {
  answer([
    { items: [ITEM], warnings: [], ageMinutes: 12 },
    { items: [ITEM], warnings: [], ageMinutes: 0 },
  ]);
  render(<Waiting />);
  await screen.findByText("snapshot 12 min old");
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await waitFor(() => expect(screen.getByText("snapshot 0 min old")).toBeTruthy());
  expect(call.mock.calls.find((c) => c[0] === "refresh_all")).toEqual(["refresh_all"]);
  expect(waitingCalls()).toBe(2);
});

test("a failed refresh shows its error and the items stay", async () => {
  answer(
    [{ items: [ITEM], warnings: [], ageMinutes: 12 }],
    { error: { command: "refresh_all", lines: ["GitHub: no GitHub token"] } },
  );
  render(<Waiting />);
  await screen.findByText("owner/repo#7: Needs me");
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  const alert = await screen.findByRole("alert");
  expect(alert.textContent).toBe("refresh_all failed: GitHub: no GitHub token");
  expect(screen.getByText("owner/repo#7: Needs me")).toBeTruthy();
  expect(waitingCalls()).toBe(2);
});

test("a snapshot event makes the view call waiting again", async () => {
  let fire: () => void = () => {};
  listen.mockImplementation(async (_event: string, handler: () => void) => {
    fire = handler;
    return unlisten;
  });
  answer([
    { items: [ITEM], warnings: [], ageMinutes: 12 },
    { items: [ITEM], warnings: [], ageMinutes: 1 },
  ]);
  render(<Waiting />);
  await screen.findByText("snapshot 12 min old");
  expect(listen.mock.calls[0][0]).toBe("snapshot");
  await act(async () => fire());
  await waitFor(() => expect(screen.getByText("snapshot 1 min old")).toBeTruthy());
  expect(waitingCalls()).toBe(2);
});

test("the view listens once and stops listening when it goes away", async () => {
  answer([[ITEM]]);
  const { unmount } = render(<Waiting />);
  await screen.findByText("owner/repo#7: Needs me");
  expect(listen).toHaveBeenCalledTimes(1);
  expect(unlisten).not.toHaveBeenCalled();
  unmount();
  await waitFor(() => expect(unlisten).toHaveBeenCalledTimes(1));
});
