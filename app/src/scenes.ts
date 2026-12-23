// DEV only: named states of the face ("scenes"), each a view and the core answers it needs,
// seeded through Tauri's `mockIPC`. The scene tests use them, and so does `npm run scenes`
// (scripts/scenes.mjs), which writes PNGs of them. The app never imports this file: scene mode in
// vite.config.ts adds it to the dev server's page, so a build holds no scene data.
import { mockIPC } from "@tauri-apps/api/mocks";
import { POPULATED_ANSWERS } from "./dev-fixtures";
import type { Constellation, SkyModel, Star } from "./sky/model";
import type { ViewName } from "./views";

export type Scene = { view: ViewName; answers: Record<string, unknown> };

// What the window itself asks on every view (App.tsx).
const WINDOW = { settings_missing: [], fleet_errors: [] };

const star = (number: number, title: string, state: Star["state"]): Star => ({
  number, title, state, url: `https://example.com/issues/${number}`,
  labels: [], size: "medium", milestone: "1.0", inFlight: false, pr: null, job: null,
});

const project = (p: Pick<Constellation, "repo" | "rank" | "radius" | "angle" | "brightness" | "features" | "drift">): Constellation => ({
  url: `https://github.com/${p.repo}`, size: 0.7, edges: [], chain: [], reuses: [], ...p,
});

const SKY: SkyModel = {
  ageMinutes: 4,
  priorityAgeDays: 2,
  constellations: [
    project({
      repo: "owner/switchboard", rank: 0, radius: 0, angle: 0, brightness: 0.6,
      features: [
        { id: "sky", title: "Sky", release: "1.0", stars: [star(301, "Sky: semantic zoom", "closed"), star(310, "Sky: label culling", "open")] },
        { id: "budget", title: "Budget", release: "1.0", stars: [star(302, "Budget: pace line", "closed"), star(312, "Budget: Claude estimate", "open")] },
        { id: "backup", title: "Backup", release: "after-1.0", stars: [] },
      ],
      drift: [
        { kind: "orphan", text: "#310 is in no ROADMAP feature", link: "https://example.com/issues/310" },
        { kind: "dark", text: "feature Backup has no issues", link: "https://example.com/ROADMAP.md" },
      ],
    }),
    project({
      repo: "owner/core", rank: 1, radius: 0.6, angle: 2.2, brightness: 0.3,
      features: [{ id: "loadout", title: "Loadout", release: "1.0", stars: [star(41, "Loadout: toolchain rows", "closed"), star(44, "Loadout: busy flag", "open")] }],
      drift: [{ kind: "stale", text: "#44 has had no activity for 30 days", link: "https://example.com/issues/44" }],
    }),
  ],
};

export const SCENES = {
  "budget-braked": {
    view: "Budget",
    answers: {
      ...WINDOW,
      budget_rows: {
        rows: [
          { pool: "claude", pct: 96.4, pace: 61, delta: 35.4, verdict: "brake", reading_age_min: 7, stale: false, why: "claude 96.4% vs pace 61.0%" },
          { pool: "gemini", pct: 41.2, pace: 60, delta: -18.8, verdict: "on-pace", reading_age_min: 5, stale: false, why: "gemini 41.2% vs pace 60.0%" },
        ],
        claude: { reading_pct: 96.4, reading_age_min: 7, estimate_tokens_since: 48200, estimate_messages: 12 },
      },
    },
  },
  "sky-with-drift": { view: "Sky", answers: { ...WINDOW, sky: SKY } },
  "waiting-empty": { view: "Waiting on you", answers: { ...WINDOW, waiting: [] } },
  populated: { view: "Waiting on you", answers: POPULATED_ANSWERS },
} satisfies Record<string, Scene>;

export type SceneName = keyof typeof SCENES;

/** Answers the core's commands from the scene `name`; any other command rejects. */
export function seedScene(name: string): Scene {
  if (!Object.prototype.hasOwnProperty.call(SCENES, name)) {
    throw new Error(`no scene "${name}" (scenes: ${Object.keys(SCENES).join(", ")})`);
  }
  const scene: Scene = SCENES[name as SceneName];
  mockIPC(<T>(command: string) =>
    Object.prototype.hasOwnProperty.call(scene.answers, command)
      ? Promise.resolve(scene.answers[command] as T)
      : Promise.reject<T>(`scene "${name}" has no answer for command "${command}"`),
  );
  return scene;
}

/** Scene mode's page script: the scene is `?scene=<name>`, else VITE_SCENE, else `populated`. */
export function seedPage(): void {
  // A Tauri window's `invoke` cannot be replaced: it keeps the real core.
  if ("__TAURI_INTERNALS__" in window) {
    console.warn("Scenes are for a plain browser; this window uses the real core.");
    return;
  }
  seedScene(new URLSearchParams(window.location.search).get("scene") || import.meta.env.VITE_SCENE || "populated");
}
