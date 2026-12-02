// Formatting helpers shared by the graph and the detail panel.
import { lang } from "./i18n";

const rtf = new Intl.RelativeTimeFormat(lang, { numeric: "auto" });
const shortDate = new Intl.DateTimeFormat(lang, { day: "numeric", month: "short", year: "numeric" });
const longDate = new Intl.DateTimeFormat(lang, { dateStyle: "full", timeStyle: "short" });

/** "3 ore fa" for recent dates, "12 mar 2025" after a week. */
export function relativeTime(epochSec: number, now = Date.now() / 1000): string {
  const d = now - epochSec;
  if (d < 60) return rtf.format(-Math.round(d), "second");
  if (d < 3600) return rtf.format(-Math.round(d / 60), "minute");
  if (d < 86400) return rtf.format(-Math.round(d / 3600), "hour");
  if (d < 7 * 86400) return rtf.format(-Math.round(d / 86400), "day");
  return shortDate.format(epochSec * 1000);
}

export const fullDate = (epochSec: number) => longDate.format(epochSec * 1000);

/** Up to two initials from an author name, generated locally (no Gravatar). */
export function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  const chars = parts.length > 1 ? [parts[0], parts[parts.length - 1]] : parts;
  return chars.map((p) => [...p][0]?.toUpperCase() ?? "").join("") || "?";
}

// Distinct, mid-saturation hues that read well on light and dark backgrounds.
const LANE_COLORS = [
  "#5b8ff9", "#f0a020", "#3fbf7f", "#e8596a", "#a77bf3",
  "#2bb7c7", "#e57ed0", "#9bbf3a", "#f07f3c", "#7f8ff0",
];
export const laneColor = (i: number) => LANE_COLORS[i % LANE_COLORS.length];

/** Stable color for an author avatar. */
export function authorColor(email: string): string {
  let h = 0;
  for (const c of email) h = (h * 31 + c.charCodeAt(0)) | 0;
  return laneColor(Math.abs(h));
}

export const shortHash = (h: string) => h.slice(0, 7);
