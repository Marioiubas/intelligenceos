import { DEMO_NOW } from "./services/mock/util";

export const short = (hash: string | null | undefined, n = 12) => (hash ? hash.slice(0, n) : "—");

export function relTime(iso: string, now = Date.now()): string {
  const s = Math.round((now - Date.parse(iso)) / 1000);
  if (Number.isNaN(s)) return iso;
  const a = Math.abs(s);
  const pre = s < 0 ? "in " : "";
  const suf = s < 0 ? "" : " ago";
  if (a < 60) return "just now";
  if (a < 3600) return `${pre}${Math.round(a / 60)} min${suf}`;
  if (a < 86400) return `${pre}${Math.round(a / 3600)} h${suf}`;
  return `${pre}${Math.round(a / 86400)} d${suf}`;
}

/** Relative time against the demo clock when the data is demo data. */
export const relFor = (iso: string, demo: boolean) => relTime(iso, demo ? DEMO_NOW : Date.now());

export const pct = (v: number | null | undefined, d = 1) => (v == null ? "—" : `${(v * 100).toFixed(d)}%`);
export const num = (v: number | null | undefined) => (v == null ? "—" : v.toLocaleString("en-GB"));
export const usd = (v: number | null | undefined, d = 2) =>
  v == null ? "—" : `$${v.toLocaleString("en-GB", { minimumFractionDigits: d, maximumFractionDigits: d })}`;
export const mb = (v: number) => (v >= 1024 ? `${(v / 1024).toFixed(v % 1024 ? 1 : 0)} GB` : `${v} MB`);
export const dur = (ms: number) => {
  const s = Math.round(ms / 1000);
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m ${s % 60}s`;
  return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
};
export const absTime = (iso: string) =>
  new Date(iso).toLocaleString("en-GB", { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit", timeZone: "UTC" }) + " UTC";
