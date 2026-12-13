/**
 * Public demo build. When NEXT_PUBLIC_STUDIO_DEMO_ONLY=1 at build time, the
 * Studio runs on demonstration data only: the live toggle is gone and the
 * /api/live bridge answers 404, so a public deployment can never read a
 * workspace even if engine variables are set by mistake.
 */
export const DEMO_ONLY = process.env.NEXT_PUBLIC_STUDIO_DEMO_ONLY === "1";
