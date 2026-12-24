// The Sky view's quiet line for what the core's read model left out.
import { render, screen } from "@testing-library/react";
import { vi } from "vitest";
import { call } from "../core";
import { Sky } from "./Sky";

vi.mock("../core", () => ({ call: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));

const SKY = {
  ageMinutes: 5,
  priorityAgeDays: null,
  constellations: [
    {
      repo: "owner/good",
      url: "https://github.com/owner/good",
      rank: 0,
      radius: 0,
      size: 1,
      angle: 0,
      brightness: 0.5,
      features: [],
      edges: [],
      chain: [],
      drift: [],
      reuses: [],
    },
  ],
};

const answer = (extra: object) => vi.mocked(call).mockReset().mockResolvedValue({ ok: { ...SKY, ...extra } });

test("a warning shows as one line at the top of the view, naming the file", async () => {
  answer({ warnings: [{ file: "/data/snapshot/a__b.json", reason: "parse: /data/snapshot/a__b.json: bad" }] });
  const { container } = render(<Sky />);
  const line = await screen.findByRole("status");
  expect(line.textContent).toBe("Left out: /data/snapshot/a__b.json");
  expect(container.querySelector('section[aria-label="Sky"]')?.firstElementChild).toBe(line);
});

test.each([{ warnings: [] }, {}])("no warning gives no status element (%o)", async (extra) => {
  answer(extra);
  render(<Sky />);
  await screen.findByRole("button", { name: "Refresh" });
  expect(screen.queryByRole("status")).toBeNull();
});
