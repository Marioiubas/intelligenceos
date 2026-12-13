/**
 * Site-wide facts. Anything that is not decided yet is null and the page
 * says so, rather than shipping a made-up address or claim.
 */
export const SITE = {
  name: "Intelligence OS",
  /** Public contact for pilot enquiries. Not chosen yet: set before publishing. */
  contactEmail: null as string | null,
  /** The recorded run the home page replays (examples/order-extraction). */
  recordedRunDate: "8 December 2026",
};

export const NAV = [
  { href: "/platform", label: "Platform" },
  { href: "/security", label: "Security" },
  { href: "/pricing", label: "Pricing" },
  { href: "/company", label: "Company" },
];
