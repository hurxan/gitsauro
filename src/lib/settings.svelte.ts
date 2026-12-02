// User preferences, kept in localStorage and applied to the document.
import { getCurrentWebview } from "@tauri-apps/api/webview";

export type Theme = "auto" | "light" | "dark";

export interface Settings {
  theme: Theme;
  /** Text size in px (13 = 100%); scales the whole UI through the webview zoom. */
  fontSize: number;
  /** Font family for diffs and hashes; empty = default. */
  monoFont: string;
  /** Git executable; empty = git from PATH. */
  gitPath: string;
  /** Seconds a local git command may run, and a network one may stay silent. */
  timeoutLocal: number;
  timeoutNetwork: number;
  /** Saved author identities to switch between (work, personal...). */
  profiles: { name: string; email: string }[];
  /** UI language; read at startup by i18n.ts. */
  language: "it" | "en";
}

const KEY = "gitsauro.settings";
const DEFAULTS: Settings = { theme: "auto", fontSize: 13, monoFont: "", gitPath: "", timeoutLocal: 300, timeoutNetwork: 300, profiles: [], language: "it" };

function load(): Settings {
  try {
    return { ...DEFAULTS, ...JSON.parse(localStorage.getItem(KEY) ?? "{}") };
  } catch {
    return { ...DEFAULTS };
  }
}

export const settings = $state<Settings>(load());
/** Bumped whenever the effective colors change, so canvases can redraw. */
export const look = $state({ version: 0, dark: false });

const media = typeof window !== "undefined" ? window.matchMedia("(prefers-color-scheme: dark)") : null;
media?.addEventListener("change", () => applySettings());

/** Saves the settings and applies theme and fonts to the document. */
export function applySettings() {
  localStorage.setItem(KEY, JSON.stringify(settings));
  const root = document.documentElement;
  if (settings.theme === "auto") delete root.dataset.theme;
  else root.dataset.theme = settings.theme;
  const size = Math.min(20, Math.max(10, settings.fontSize || 13));
  getCurrentWebview().setZoom(size / 13).catch(() => {}); // unsupported zoom just keeps 100%
  if (settings.monoFont.trim()) root.style.setProperty("--font-mono", `${JSON.stringify(settings.monoFont.trim())}, ui-monospace, monospace`);
  else root.style.removeProperty("--font-mono");
  look.dark = settings.theme === "dark" || (settings.theme === "auto" && !!media?.matches);
  look.version++;
}
