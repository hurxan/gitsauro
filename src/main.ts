import { mount } from "svelte";
import "./styles/theme.css";
import App from "./App.svelte";

// Native feel: no browser context menu (Reload, Inspect…) except the text-editing one in fields.
// GitSauro's own menus call preventDefault themselves and still open.
window.addEventListener("contextmenu", (e) => {
  const t = e.target as HTMLElement | null;
  if (!t?.closest("input, textarea, [contenteditable]")) e.preventDefault();
});

export default mount(App, { target: document.getElementById("app")! });
