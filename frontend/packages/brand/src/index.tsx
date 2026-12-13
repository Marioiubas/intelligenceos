import type { SVGProps } from "react";

/**
 * The mark is a 2×2 grid: three cells are the three places a model can run
 * (solid = owned, hatched = confidential, outline = external) and the fourth
 * is the ledger that records the decision. It doubles as a legend for the
 * location patterns used throughout the product.
 */
export function Mark({ size = 20, ...props }: { size?: number } & SVGProps<SVGSVGElement>) {
  const id = "intelos-hatch";
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 20 20"
      fill="none"
      aria-hidden="true"
      {...props}
    >
      <defs>
        <pattern id={id} width="3" height="3" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
          <rect width="1.2" height="3" fill="currentColor" />
        </pattern>
      </defs>
      <rect x="1" y="1" width="8" height="8" rx="1.5" fill="currentColor" />
      <rect x="11" y="1" width="8" height="8" rx="1.5" fill={`url(#${id})`} />
      <rect x="11.6" y="1.6" width="6.8" height="6.8" rx="1.1" stroke="currentColor" strokeWidth="1.2" fill="none" />
      <rect x="1.6" y="11.6" width="6.8" height="6.8" rx="1.1" stroke="currentColor" strokeWidth="1.2" />
      <path d="M11 13.5h8M11 17h5.5" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
    </svg>
  );
}

export function Wordmark({ className }: { className?: string }) {
  return (
    <span className={className} style={{ display: "inline-flex", alignItems: "center", gap: 8 }}>
      <Mark />
      <span style={{ fontWeight: 650, letterSpacing: "-0.01em" }}>
        Intelligence&nbsp;OS
      </span>
    </span>
  );
}

/** The four engines and the plain-language job each does for a customer. */
export const ENGINES = [
  {
    id: "computemesh",
    name: "ComputeMesh",
    job: "Pools the computers you already own into one cluster",
    license: "MIT or Apache-2.0",
    repo: "https://github.com/Marioiubas/computemesh",
  },
  {
    id: "neuralsurgeon",
    name: "NeuralSurgeon",
    job: "Checks training runs and adapts open models to your data",
    license: "Apache-2.0",
    repo: "https://github.com/Marioiubas/NeuralSurgeon",
  },
  {
    id: "codeproof",
    name: "CodeProof",
    job: "Verifies that code, models and agents do what they claim",
    license: "MIT",
    repo: "https://github.com/Marioiubas/codeproof",
  },
  {
    id: "aegisq",
    name: "AegisQ",
    job: "Inventories your cryptography and plans post-quantum migration",
    license: "Private until independently reviewed",
    repo: null,
  },
] as const;

export type EngineId = (typeof ENGINES)[number]["id"];
