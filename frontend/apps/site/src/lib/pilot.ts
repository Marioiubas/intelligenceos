/**
 * Pilot application: the fields, their limits and validation, shared by the
 * form and the route so both enforce the same rules.
 */
export const VOLUMES = ["Under 10,000", "10,000 to 100,000", "100,000 to 1 million", "Over 1 million", "Not sure"] as const;

export type PilotApplication = {
  name: string;
  email: string;
  company: string;
  workflow: string;
  volume: (typeof VOLUMES)[number];
  hardware: string;
};

const LIMITS = { name: 120, email: 200, company: 160, workflow: 2000, hardware: 600 } as const;

/** Returns the cleaned application, or a field → message map of problems. */
export function validatePilot(input: Record<string, unknown>): { ok: true; value: PilotApplication } | { ok: false; errors: Record<string, string> } {
  const s = (k: string) => (typeof input[k] === "string" ? (input[k] as string).trim() : "");
  const value = { name: s("name"), email: s("email"), company: s("company"), workflow: s("workflow"), volume: s("volume"), hardware: s("hardware") };
  const errors: Record<string, string> = {};
  if (!value.name) errors.name = "Enter your name.";
  if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value.email)) errors.email = "Enter an email address we can reply to.";
  if (!value.company) errors.company = "Enter your company.";
  if (value.workflow.length < 20) errors.workflow = "Describe the workflow in a sentence or two.";
  if (!(VOLUMES as readonly string[]).includes(value.volume)) errors.volume = "Choose a monthly volume.";
  for (const [k, max] of Object.entries(LIMITS)) {
    if (value[k as keyof typeof value].length > max) errors[k] = `Keep this under ${max} characters.`;
  }
  return Object.keys(errors).length ? { ok: false, errors } : { ok: true, value: value as PilotApplication };
}
