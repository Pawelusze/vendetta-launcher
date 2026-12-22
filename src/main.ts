import "./styles/fonts.css";
import "./styles/global.css";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { mount } from "svelte";

document.documentElement.dataset.platform = navigator.userAgent.includes("Mac") ? "mac" : "desktop";

const windowLabel = getCurrentWindow().label;

if (import.meta.env.PROD) {
  document.addEventListener("contextmenu", (event) => {
    const target = event.target as HTMLElement;
    if (!target.closest("input, .lines")) event.preventDefault();
  });
}

document.addEventListener("focusin", (event) => {
  if (!(event.target instanceof HTMLInputElement)) return;
  event.target.autocomplete = "off";
  event.target.spellcheck = false;
  event.target.setAttribute("autocorrect", "off");
  event.target.setAttribute("autocapitalize", "off");
});

const target = document.getElementById("app")!;

if (windowLabel === "console") {
  document.documentElement.dataset.ready = "true";
  void import("./features/console/ConsoleWindow.svelte").then(({ default: ConsoleWindow }) => {
    mount(ConsoleWindow, { target });
  });
} else {
  const booted = import("./state/boot").then(({ boot }) => boot()).catch(() => {});
  const app = import("./app/App.svelte");
  void Promise.all([app, booted]).then(([{ default: App }]) => {
    mount(App, { target });
  });
}
