/** Deterministic helpers so demo data renders identically on server and client. */

export function prng(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = s;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** A stable 64-hex-char pseudo digest. Demo only: not a real SHA-256. */
export function fakeDigest(input: string): string {
  let h1 = 0x811c9dc5;
  let out = "";
  for (let round = 0; round < 8; round++) {
    for (let i = 0; i < input.length; i++) {
      h1 ^= input.charCodeAt(i) + round * 131;
      h1 = Math.imul(h1, 0x01000193) >>> 0;
    }
    out += h1.toString(16).padStart(8, "0");
  }
  return out;
}

/** ISO timestamp `minutesAgo` before a fixed demo "now". */
export const DEMO_NOW = Date.parse("2026-12-13T15:30:00Z");
export function ago(minutes: number): string {
  return new Date(DEMO_NOW - minutes * 60_000).toISOString().replace(/\.\d{3}Z$/, "Z");
}

export function sleep(ms: number) {
  return new Promise((r) => setTimeout(r, ms));
}
