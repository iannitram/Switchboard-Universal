// The Waiting on you view's quiet line for snapshot files the core left out.
import { render, screen } from "@testing-library/react";
import { vi } from "vitest";
import { call } from "../core";
import { Waiting } from "./Waiting";

vi.mock("../core", () => ({ call: vi.fn() }));

const ITEM = {
  what: "Book the dentist",
  why: "CalDAV task due today",
  source: "caldav",
  link: "caldav:3f1c-dentist",
  action: "Mark done",
  since: 1762360000,
};

const answer = (warnings: { file: string; reason: string }[]) =>
  vi.mocked(call).mockReset().mockResolvedValue({ ok: { items: [ITEM], warnings } });

test("a warning shows as one line at the top of the view, naming each file", async () => {
  answer([
    { file: "/data/snapshot/a__b.json", reason: "parse: /data/snapshot/a__b.json: bad" },
    { file: "/data/snapshot/c__d.json", reason: "parse: /data/snapshot/c__d.json: worse" },
  ]);
  const { container } = render(<Waiting />);
  const line = await screen.findByRole("status");
  expect(line.textContent).toBe("Left out: /data/snapshot/a__b.json, /data/snapshot/c__d.json");
  expect(container.firstElementChild).toBe(line);
  expect(screen.getByText("/data/snapshot/c__d.json").getAttribute("title")).toBe("parse: /data/snapshot/c__d.json: worse");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.getByRole("article").getAttribute("aria-label")).toBe("Book the dentist");
  expect(call).toHaveBeenCalledTimes(1);
});

test("no warning gives no status element", async () => {
  answer([]);
  render(<Waiting />);
  await screen.findByRole("article");
  expect(screen.queryByRole("status")).toBeNull();
});
