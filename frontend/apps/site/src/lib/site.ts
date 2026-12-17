import { BRAND } from "@intelos/brand";

/**
 * Site-wide facts. Anything that is not decided yet is null and the page
 * says so, rather than shipping a made-up address or claim.
 */
export const SITE = {
  name: BRAND.name,
  /**
   * The founder block on /company. Hidden while null: fill it in with real
   * details only (name, one or two lines, optional public links).
   */
  founder: null as null | { name: string; role: string; bio: string; links?: { label: string; href: string }[] },
  /** The public, demonstration-data-only build of the Studio. */
  demoUrl: "https://intelligenceos-demo.vercel.app",
  /** The recorded run the home page replays (examples/order-extraction). */
  recordedRunDate: "8 December 2026",
};

export const NAV = [
  { href: "/platform", label: "Platform" },
  { href: "/security", label: "Security" },
  { href: "/pricing", label: "Pricing" },
  { href: "/company", label: "Company" },
];
