/// <reference types="vite/client" />
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { call } from "../core";
import { Repos } from "./Repos";

vi.mock("../core", () => ({ call: vi.fn() }));
const mockCall = vi.mocked(call);
const HINT =
  "One owner/name per line, most important first. A repo taken off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk.";
const findField = () => screen.findByLabelText("Repos to watch") as Promise<HTMLTextAreaElement>;

beforeEach(() => {
  mockCall.mockReset();
  mockCall.mockResolvedValue({ error: { command: "not in this test", lines: [] } });
});

test("shows stored repos one per line and the hint", async () => {
  mockCall.mockResolvedValueOnce({ ok: { order: ["a/one", "b/two"], updated_at: 100, note: null } });
  render(<Repos />);
  const field = await findField();
  expect(field.value).toBe("a/one\nb/two");
  expect(screen.getByText(HINT)).toBeTruthy();
  expect(screen.queryByRole("status")).toBeNull();
});

test("error or missing order list shows an empty textarea", async () => {
  mockCall.mockResolvedValueOnce({ ok: { settings: {} } });
  render(<Repos />);
  const field = await findField();
  expect(field.value).toBe("");
});

test("Save repos trims lines, drops blanks, calls repos_save, and shows Saved", async () => {
  mockCall.mockResolvedValueOnce({ ok: { order: [], updated_at: null, note: null } });
  mockCall.mockResolvedValueOnce({ ok: { order: ["a/one", "b/two"], updated_at: 100, note: null } });
  render(<Repos />);
  const field = await findField();
  fireEvent.change(field, { target: { value: "  a/one  \n\n   b/two \n" } });
  fireEvent.click(screen.getByRole("button", { name: "Save repos" }));
  expect(await screen.findByText("Saved")).toBeTruthy();
  expect(mockCall).toHaveBeenLastCalledWith("repos_save", { order: ["a/one", "b/two"] });
  expect(document.querySelector('[data-part="repos-note"]')).toBeNull();
});

test("shows note in data-part=repos-note status element under Saved when present", async () => {
  const note =
    "Taken off the list: b/two. A repo off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk.";
  mockCall.mockResolvedValueOnce({ ok: { order: ["a/one", "b/two"], updated_at: 100, note: null } });
  mockCall.mockResolvedValueOnce({ ok: { order: ["a/one"], updated_at: 101, note } });
  render(<Repos />);
  const field = await findField();
  expect(field.value).toBe("a/one\nb/two");
  fireEvent.change(field, { target: { value: "a/one" } });
  fireEvent.click(screen.getByRole("button", { name: "Save repos" }));
  expect(await screen.findByText("Saved")).toBeTruthy();
  const status = screen.getByRole("status");
  expect(status.getAttribute("data-part")).toBe("repos-note");
  expect(status.textContent).toBe(note);
});

test("refused save shows error lines in alert, keeps typed text, and shows no note", async () => {
  mockCall.mockResolvedValueOnce({ ok: { order: ["a/one"], updated_at: 100, note: null } });
  mockCall.mockResolvedValueOnce({ error: { command: "repos_save", lines: ["repos: `bad` is not owner/name"] } });
  render(<Repos />);
  const field = await findField();
  expect(field.value).toBe("a/one");
  fireEvent.change(field, { target: { value: "bad" } });
  fireEvent.click(screen.getByRole("button", { name: "Save repos" }));
  expect((await screen.findByRole("alert")).textContent).toContain("repos: `bad` is not owner/name");
  expect(field.value).toBe("bad");
  expect(screen.queryByText("Saved")).toBeNull();
  expect(document.querySelector('[data-part="repos-note"]')).toBeNull();
});
