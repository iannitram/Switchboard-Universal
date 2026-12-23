import { defineConfig, loadEnv, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

// Scene mode: seeds the page with a scene (src/scenes.ts) before the face's own script runs.
const scenes: Plugin = {
  name: "switchboard-scenes",
  apply: "serve",
  transformIndexHtml: () => [
    { tag: "script", attrs: { type: "module" }, children: 'import { seedPage } from "/src/scenes.ts"; seedPage();', injectTo: "head-prepend" },
  ],
};

// The React face. Tauri serves `dist/` (tauri.conf.json `frontendDist`); `npm run dev` serves
// on 5173 for `tauri dev`. Face tests run in jsdom with vitest.
export default defineConfig(({ mode }) => {
  // DEV only: VITE_FIXTURE=1 (.env.development.local, or set by `npm run scenes`) is scene mode: a
  // scene's answers stand in for the core. Never active in tests or builds.
  const fixture = mode === "development" && !!loadEnv(mode, process.cwd(), "VITE_").VITE_FIXTURE;
  return {
    plugins: [react(), ...(fixture ? [scenes] : [])],
    clearScreen: false,
    server: { port: 5173, strictPort: true },
    test: { environment: "jsdom", globals: true },
  };
});
