import { createElement } from "react";
import { cleanup, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { clearMocks } from "@tauri-apps/api/mocks";
import { SCENES, seedScene, type SceneName } from "./scenes";
import { VIEWS } from "./views";

// One text per scene that only that scene's state shows.
const SHOWS: Record<SceneName, string> = {
  "budget-braked": "brake",
  "sky-with-drift": "switchboard: #310 is in no ROADMAP feature",
  "waiting-empty": "Nothing is waiting on you.",
  populated: "Review PR #312: sky label culling",
};

afterEach(() => {
  cleanup();
  clearMocks();
});

test.each(Object.keys(SCENES) as SceneName[])("the %s scene renders its view", async (name) => {
  const scene = seedScene(name);
  render(createElement(VIEWS[scene.view]));
  expect(await screen.findByText(SHOWS[name])).toBeTruthy();
});

test("a command a scene does not answer rejects, naming the scene and the command", async () => {
  seedScene("waiting-empty");
  await expect(invoke("sky")).rejects.toMatch(/"waiting-empty".*"sky"/);
  await expect(invoke("toString")).rejects.toMatch(/"toString"/);
});

test("an unknown scene name is refused", () => {
  expect(() => seedScene("nope")).toThrow(/no scene "nope"/);
});
