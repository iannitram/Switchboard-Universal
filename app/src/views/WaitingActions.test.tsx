/// <reference types="vite/client" />
// WAIT-1 (#568): each Waiting on you item's one action works. A link that is a web address opens
// once in the browser; any other link (a backup folder, the priority file, `handoff:`) is copied
// with a `Copied:` line; a guarded request still opens its confirm step and opens or copies nothing.
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, vi } from "vitest";
import { call } from "../core";
import { Waiting, type WaitingItemData } from "./Waiting";

const { openUrl } = vi.hoisted(() => ({ openUrl: vi.fn() }));
vi.mock("../core", () => ({ call: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl }));

const ISSUE: WaitingItemData = {
  what: "owner/repo#7: Needs me",
  why: "Labelled needs-ian.",
  source: { NeedsMe: { repo: "owner/repo", number: 7 } },
  link: "https://github.com/owner/repo/issues/7",
  action: "Open issue",
  since: 1_800_000_000,
};
const PR: WaitingItemData = {
  what: "owner/repo#12: Review me",
  why: "Labelled needs-ian.",
  source: { NeedsMe: { repo: "owner/repo", number: 12 } },
  link: "https://github.com/owner/repo/pull/12",
  action: "Open PR",
  since: 1_800_000_000,
};
const BACKUP: WaitingItemData = {
  what: "Check the owner/repo backup",
  why: "The new backup was refused and the old one kept: a check.",
  source: { RefusedBackup: { repo: "owner/repo" } },
  link: "/data/backups/owner-repo",
  action: "Open the backup folder",
  since: 1_800_000_000,
};
const ARCHIVE: WaitingItemData = {
  what: "Archive owner/repo, asked from the CLI",
  why: "Asked for from the CLI or MCP; only the app can do it, after I confirm (CORE-3).",
  source: { GuardedAction: { text: "Archive owner/repo to archive owner/repo" } },
  link: "https://github.com/owner/repo",
  action: "Confirm in the app",
  since: 1_800_000_000,
};

const openSpy = () => vi.spyOn(window, "open").mockImplementation(() => null);
const confirmGroup = () => screen.queryByRole("group", { name: "Confirm" });

function clipboard(writeText: ReturnType<typeof vi.fn> | undefined) {
  Object.defineProperty(navigator, "clipboard", {
    value: writeText === undefined ? undefined : { writeText },
    configurable: true,
  });
}

beforeEach(() => {
  vi.mocked(call).mockReset();
  vi.mocked(call).mockResolvedValue({ ok: [ISSUE, PR, BACKUP, ARCHIVE] } as never);
});

afterEach(() => {
  vi.restoreAllMocks();
});

test("Open issue opens that item's link once and shows no confirm step", async () => {
  const open = openSpy();
  render(<Waiting />);
  fireEvent.click(await screen.findByRole("button", { name: "Open issue" }));
  expect(open).toHaveBeenCalledTimes(1);
  expect(open).toHaveBeenCalledWith("https://github.com/owner/repo/issues/7", "_blank", "noopener");
  expect(confirmGroup()).toBeNull();
});

test("Open PR opens that item's link once", async () => {
  const open = openSpy();
  render(<Waiting />);
  fireEvent.click(await screen.findByRole("button", { name: "Open PR" }));
  expect(open).toHaveBeenCalledTimes(1);
  expect(open.mock.calls[0][0]).toBe("https://github.com/owner/repo/pull/12");
});

test("Open the backup folder copies the folder path and says so", async () => {
  openSpy();
  const writeText = vi.fn().mockResolvedValue(undefined);
  clipboard(writeText);
  render(<Waiting />);
  fireEvent.click(await screen.findByRole("button", { name: "Open the backup folder" }));
  expect(writeText).toHaveBeenCalledWith("/data/backups/owner-repo");
  const line = await screen.findByRole("status");
  expect(line.textContent).toBe("Copied: /data/backups/owner-repo");
  expect(window.open).not.toHaveBeenCalled();
});

test("when the clipboard refuses, the status line is the link itself", async () => {
  openSpy();
  clipboard(vi.fn().mockRejectedValue(new Error("denied")));
  render(<Waiting />);
  fireEvent.click(await screen.findByRole("button", { name: "Open the backup folder" }));
  await waitFor(() => expect(screen.getByRole("status").textContent).toBe("/data/backups/owner-repo"));
});

test("when there is no clipboard, the status line is the link itself", async () => {
  openSpy();
  clipboard(undefined);
  render(<Waiting />);
  fireEvent.click(await screen.findByRole("button", { name: "Open the backup folder" }));
  await waitFor(() => expect(screen.getByRole("status").textContent).toBe("/data/backups/owner-repo"));
});

test("Confirm in the app opens the confirm step and opens or copies nothing", async () => {
  const open = openSpy();
  const writeText = vi.fn().mockResolvedValue(undefined);
  clipboard(writeText);
  render(<Waiting />);
  fireEvent.click(await screen.findByRole("button", { name: "Confirm in the app" }));
  expect(confirmGroup()).not.toBeNull();
  expect(open).not.toHaveBeenCalled();
  expect(writeText).not.toHaveBeenCalled();
});

test("inside Tauri a web link opens once through the opener, not as a new tab", async () => {
  const open = openSpy();
  openUrl.mockReset().mockResolvedValue(undefined);
  Object.defineProperty(window, "__TAURI_INTERNALS__", { value: {}, configurable: true });
  try {
    render(<Waiting />);
    fireEvent.click(await screen.findByRole("button", { name: "Open issue" }));
    expect(openUrl.mock.calls).toEqual([["https://github.com/owner/repo/issues/7"]]);
    expect(open).not.toHaveBeenCalled();
  } finally {
    delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  }
});

test.each(["javascript:alert(1)", " https://example.invalid", "file:///etc/hosts", "x\nhttps://example.invalid", "handoff:h-1"])(
  "a link that is not a web address is copied, never opened: %j",
  async (link) => {
    vi.mocked(call).mockResolvedValue({ ok: [{ ...BACKUP, link }] } as never);
    const open = openSpy();
    const writeText = vi.fn().mockResolvedValue(undefined);
    clipboard(writeText);
    render(<Waiting />);
    fireEvent.click(await screen.findByRole("button", { name: "Open the backup folder" }));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith(link));
    expect(open).not.toHaveBeenCalled();
    await screen.findByRole("status");
  },
);

// core's `autopilot::passes::refused_merge_item`: a guarded action's source, but nothing to confirm.
test("a merge the autopilot was refused opens its PR and shows no confirm step", async () => {
  const link = "https://github.com/owner/repo/pull/7";
  const refused = { ...PR, what: "Merge owner/repo#7", source: { GuardedAction: { text: "Merge owner/repo#7" } }, link };
  vi.mocked(call).mockResolvedValue({ ok: [refused] } as never);
  const open = openSpy();
  render(<Waiting />);
  fireEvent.click(await screen.findByRole("button", { name: "Open PR" }));
  expect(open.mock.calls).toEqual([[link, "_blank", "noopener"]]);
  expect(confirmGroup()).toBeNull();
});
