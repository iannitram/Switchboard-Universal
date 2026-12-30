// FD-6: a move that carried the earlier summary, because no model could write a new one, says so.
import { act, fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { Chat, type ChatRoute } from "./Chat";

vi.mock("../core", () => ({ call: vi.fn() }));

const NOTE =
  "The summary was not rewritten: deepseek may not spend now and local Qwen did not write it. The packet carries the summary from before.";
const BASE: ChatRoute = {
  step: "labeller",
  kind: "general-question",
  pick: { to: "service", service: "qwen", model: "qwen-small" },
  handoff_id: "t",
  text: "Tabs.",
  service: "qwen",
  model: "qwen-small",
};

async function ask(text: string) {
  const box = screen.getByRole("textbox", { name: "Message" }) as HTMLTextAreaElement;
  fireEvent.change(box, { target: { value: text } });
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
  });
}

test("a move with a summary note shows it; a reply without one shows no such line", async () => {
  const send = vi
    .fn()
    .mockResolvedValueOnce({ ok: { ...BASE, moved_from: "deepseek deepseek-chat", summary_note: NOTE } })
    .mockResolvedValueOnce({ ok: BASE });
  const { container } = render(<Chat send={send} implicit={vi.fn().mockResolvedValue({ ok: null })} />);
  await ask("tabs or spaces");
  const line = container.querySelector('[data-part="summary-note"]');
  expect(line?.textContent).toBe(NOTE);
  expect(line?.getAttribute("role")).toBe("status");
  await ask("and for yaml");
  expect(container.querySelector('[data-part="summary-note"]')).toBeNull();
});
