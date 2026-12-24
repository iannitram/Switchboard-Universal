// `npm run scenes [-- --only <scene>]`: starts the Vite dev server in scene mode (src/scenes.ts),
// opens each scene in Playwright's Chromium and writes scenes-out/<scene>-<width>x<height>.png.
// The idea of rendering named states to PNG is from storytold/craft-anything (no code reused).
// Once per machine: `npx playwright install chromium`.
import { mkdir } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { chromium } from "playwright";
import { createServer } from "vite";

const SIZES = [
  { width: 1280, height: 800 },
  { width: 800, height: 1280 },
];
// Long enough for the lazy 3D sky to load and draw.
const SETTLE_MS = 2000;

const { values } = parseArgs({ options: { only: { type: "string" } } });

const root = fileURLToPath(new URL("..", import.meta.url));
const out = fileURLToPath(new URL("../scenes-out/", import.meta.url));
process.chdir(root);
process.env.VITE_FIXTURE = "1";
// A developer's own .env.development.local must not move the sky.
for (const key of ["OPEN", "STAR", "NEAR", "DIST", "AZ", "ELEV", "LENS", "SEARCH", "STAGES", "FPS"]) {
  process.env[`VITE_SKY_${key}`] = "";
}

const server = await createServer({ root, mode: "development", server: { port: 5183, strictPort: false } });
let browser;
try {
  await server.listen();
  const base = server.resolvedUrls.local[0];
  const { SCENES } = await server.ssrLoadModule("/src/scenes.ts");
  const names = values.only === undefined ? Object.keys(SCENES) : [values.only];
  const unknown = names.find((name) => !Object.hasOwn(SCENES, name));
  if (unknown !== undefined) throw new Error(`no scene "${unknown}" (scenes: ${Object.keys(SCENES).join(", ")})`);

  await mkdir(out, { recursive: true });
  // SwiftShader draws the 3D sky on a machine without a GPU.
  browser = await chromium.launch({ args: ["--enable-unsafe-swiftshader"] });
  for (const name of names) {
    for (const viewport of SIZES) {
      const page = await browser.newPage({ viewport, reducedMotion: "reduce" });
      const failures = [];
      page.on("pageerror", (error) => failures.push(error.message));
      await page.goto(`${base}?scene=${name}`);
      await page.getByRole("navigation", { name: "Views" }).getByRole("button", { name: SCENES[name].view }).click();
      await page.waitForLoadState("networkidle");
      await page.waitForTimeout(SETTLE_MS);
      if (failures.length > 0) throw new Error(`${name}: ${failures.join("; ")}`);
      const file = `${out}${name}-${viewport.width}x${viewport.height}.png`;
      await page.screenshot({ path: file });
      console.log(file);
      await page.close();
    }
  }
} finally {
  await browser?.close();
  await server.close();
}
