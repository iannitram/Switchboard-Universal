// WAIT-1 (#619): a Claude handoff that could not be added to Waiting on you says so in the chat.
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { call } from "../core";
import { Chat, type ChatRoute } from "./Chat";

vi.mock("../core", () => ({ call: vi.fn() }));
const mockCall = vi.mocked(call);

const NOTE = "This handoff could not be added to Waiting on you: waiting/local.json does not read";
const HANDOFF: ChatRoute = {
  step: "explicit ask claude",
  kind: null,
  pick: { to: "claude-handoff", reason: "ask claude" },
};

async function ask(text: string) {
  const box = screen.getByRole("textbox", { name: "Message" }) as HTMLTextAreaElement;
  fireEvent.change(box, { target: { value: text } });
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
  });
}

beforeEach(() => {
  mockCall.mockReset();
});

test("a handoff that is not listed says so; a listed one says nothing", async () => {
  const send = vi
    .fn()
    .mockResolvedValueOnce({ ok: { ...HANDOFF, handoff_note: NOTE } })
    .mockResolvedValueOnce({ ok: HANDOFF });
  const { container } = render(<Chat send={send} />);
  await ask("ask Claude about it");
  const note = container.querySelector('[data-part="handoff-note"]');
  expect(note?.textContent).toBe(NOTE);
  expect(note?.getAttribute("role")).toBe("alert");
  await ask("ask Claude about that");
  expect(container.querySelector('[data-part="handoff-note"]')).toBeNull();
});
