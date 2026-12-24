// WAIT-1, FD-8 (#570): pressing Open in Claude takes the handoff out of Waiting on you. The Chat
// view names it by the prompt it copied; the Waiting view names it by the item's handoff id and
// copies the prompt that comes back.
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { call } from "../core";
import { Chat } from "./Chat";
import { HANDOFF_COPIED, HANDOFF_GONE, HANDOFF_UNCOPIED, Waiting, type WaitingItemData } from "./Waiting";

vi.mock("../core", () => ({ call: vi.fn() }));
const mockCall = vi.mocked(call);

const PROMPT = "Summary\nMonads.\n\nAsk\nrefactor it";
const ITEM: WaitingItemData = {
  what: "Open the Claude handoff: refactor it",
  why: "A chat was handed to Claude and is not opened yet (FD-8).",
  source: { Handoff: { handoff_id: "ask-0123" } },
  link: "handoff:ask-0123",
  action: "Open in Claude",
  since: 1_800_000_000,
};

const writeText = vi.fn();

beforeEach(() => {
  mockCall.mockReset();
  writeText.mockReset().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
});

const opened = () => mockCall.mock.calls.filter(([command]) => command === "handoff_opened");

test("the Chat view's Open in Claude names the prompt it copied", async () => {
  mockCall.mockResolvedValue({ ok: null } as never);
  const send = vi.fn().mockResolvedValue({
    ok: { step: "rules", kind: null, pick: { to: "claude-handoff", reason: "tools" }, packet: PROMPT },
  });
  render(<Chat send={send} />);
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "refactor it" } });
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
  });
  expect(opened()).toEqual([]);
  fireEvent.click(screen.getByRole("button", { name: "Open in Claude" }));
  expect(writeText).toHaveBeenCalledWith(PROMPT);
  expect(opened()).toEqual([["handoff_opened", { prompt: PROMPT }]]);
});

test("a moved chat's Open in Claude also names the chat, which its handoff is kept under", async () => {
  mockCall.mockResolvedValue({ ok: null } as never);
  const send = vi.fn().mockResolvedValue({
    ok: { step: "rules", kind: null, pick: { to: "claude-handoff", reason: "tools" }, packet: PROMPT, handoff_id: "chat-7" },
  });
  render(<Chat send={send} />);
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "refactor it" } });
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
  });
  fireEvent.click(screen.getByRole("button", { name: "Open in Claude" }));
  expect(opened()).toEqual([["handoff_opened", { prompt: PROMPT, id: "chat-7" }]]);
});

test("the Waiting view's Open in Claude copies the stored prompt and reads again", async () => {
  let items = [ITEM];
  mockCall.mockImplementation((async (command: string) => {
    if (command === "handoff_opened") {
      items = [];
      return { ok: PROMPT };
    }
    return { ok: { items, warnings: [], ageMinutes: null } };
  }) as never);
  render(<Waiting />);
  fireEvent.click(await screen.findByRole("button", { name: "Open in Claude" }));
  await waitFor(() => expect(writeText).toHaveBeenCalledWith(PROMPT));
  expect(opened()).toEqual([["handoff_opened", { id: "ask-0123" }]]);
  expect(writeText).toHaveBeenCalledTimes(1);
  await screen.findByText("Nothing is waiting on you.");
  // The status line says what happened and does not repeat the prompt.
  expect(screen.getByRole("status").textContent).toBe(HANDOFF_COPIED);
  expect(document.body.textContent).not.toContain("Monads.");
});

test("a prompt the clipboard refuses is shown whole, to copy by hand", async () => {
  writeText.mockRejectedValue(new Error("not allowed"));
  let items = [ITEM];
  mockCall.mockImplementation((async (command: string) => {
    if (command === "handoff_opened") {
      items = [];
      return { ok: PROMPT };
    }
    return { ok: { items, warnings: [], ageMinutes: null } };
  }) as never);
  render(<Waiting />);
  fireEvent.click(await screen.findByRole("button", { name: "Open in Claude" }));
  const box = (await screen.findByLabelText(HANDOFF_UNCOPIED)) as HTMLTextAreaElement;
  expect(box.value).toBe(PROMPT);
  expect(box.readOnly).toBe(true);
  expect(screen.queryByText(HANDOFF_COPIED)).toBeNull();
  await screen.findByText("Nothing is waiting on you.");
  expect(screen.getByLabelText(HANDOFF_UNCOPIED)).toBeTruthy();
});

test("a handoff with no stored prompt copies nothing and reads again", async () => {
  let items = [ITEM];
  mockCall.mockImplementation((async (command: string) => {
    if (command === "handoff_opened") {
      items = [];
      return { ok: null };
    }
    return { ok: { items, warnings: [], ageMinutes: null } };
  }) as never);
  render(<Waiting />);
  fireEvent.click(await screen.findByRole("button", { name: "Open in Claude" }));
  await screen.findByText("Nothing is waiting on you.");
  expect(writeText).not.toHaveBeenCalled();
  expect(screen.getByRole("status").textContent).toBe(HANDOFF_GONE);
});

test("a failed open shows the error and keeps the item", async () => {
  mockCall.mockImplementation((async (command: string) =>
    command === "handoff_opened"
      ? { error: { command, lines: ["local.json does not parse"] } }
      : { ok: { items: [ITEM], warnings: [], ageMinutes: null } }) as never);
  render(<Waiting />);
  fireEvent.click(await screen.findByRole("button", { name: "Open in Claude" }));
  await screen.findByText("local.json does not parse");
  expect(screen.getByRole("button", { name: "Open in Claude" })).toBeTruthy();
  expect(writeText).not.toHaveBeenCalled();
});
