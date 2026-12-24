// The Sky view's refusal keeps the line for what the core's read left out (GH-1, SHELL-3).
import { invoke } from "@tauri-apps/api/core";
import { render, screen } from "@testing-library/react";
import { vi } from "vitest";
import { call } from "../core";
import { Sky } from "./Sky";

vi.mock("../core", () => ({ call: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));

const ERROR = { command: "sky", lines: ["GitHub: no snapshot yet"] };
const WARNINGS = [{ file: "/d/snapshot/o__a.json", reason: "bad" }];

const refuse = (extra: object) =>
  vi.mocked(call).mockReset().mockResolvedValue({ error: { ...ERROR, ...extra } });

test("the refusal shows what was left out, above the alert and Refresh", async () => {
  refuse({ warnings: WARNINGS });
  const { container } = render(<Sky />);
  const line = await screen.findByRole("status");
  expect(line.textContent).toBe("Left out: /d/snapshot/o__a.json");
  expect(container.firstElementChild).toBe(line);
  expect(screen.getByRole("alert").textContent).toBe("sky failed: GitHub: no snapshot yet");
  expect(screen.getByRole("button", { name: "Refresh" })).toBeTruthy();
});

test("a refusal without warnings shows no Left out line", async () => {
  refuse({});
  render(<Sky />);
  await screen.findByRole("alert");
  expect(screen.queryByRole("status")).toBeNull();
  expect(screen.queryByText(/Left out:/)).toBeNull();
});

test.each([{ warnings: WARNINGS }, {}])("call keeps the warnings of a thrown error (%o)", async (extra) => {
  const real = await vi.importActual<typeof import("../core")>("../core");
  vi.mocked(invoke).mockReset().mockRejectedValue({ ...ERROR, ...extra });
  expect(await real.call("sky")).toStrictEqual({ error: { ...ERROR, ...extra } });
});
