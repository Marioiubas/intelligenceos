import type { Metadata } from "next";
import Link from "next/link";
import { PageIntro, Section } from "@/components/page-intro";
import { PageMotion } from "@/components/page-motion";
import { ShareCalculator } from "@/components/share-calculator";

export const metadata: Metadata = { title: "Pricing" };

const PLANS = [
  { name: "Community", price: "€0", for: "The open-source engines, run locally by you.", items: ["ComputeMesh (Fabric)", "NeuralSurgeon (Forma)", "CodeProof (Evidence)", "Sandbox (Boundary)"] },
  { name: "Pro", price: "€29", per: "a month", for: "Individuals who want their evidence kept and searchable.", items: ["Hosted evidence history", "Saved policies"] },
  { name: "Team", price: "€199", per: "a month", for: "A team running AI on its own hardware.", items: ["Shared workspace and ledger", "Protected deployment gates", "Workers on your own machines", "Audit history"] },
  { name: "Enterprise", price: "Custom", for: "Regulated companies and on-premises deployments.", items: ["On-premises", "Single sign-on", "Security policy management", "Cryptographic inventories", "Support"] },
];

export default function Pricing() {
  return (
    <>
      <PageIntro title="Nothing is for sale yet." mark={[36, 64]}>
        <p>
          We start with pilots, delivered by hand, at €100 to €300 a month for a team. The plans below are the prices we expect to test, not a price list. We will change them once pilots show what customers actually pay for.
        </p>
      </PageIntro>

      <section className="wrap">
        <div className="mb-4 inline-flex items-center gap-2 rounded-control border border-dashed border-line-strong px-3 py-1.5 text-sm text-muted">Hypotheses, not validated</div>
        <div data-anim="stagger" className="grid gap-px overflow-hidden rounded-panel border border-line bg-line md:grid-cols-2 lg:grid-cols-4">
          {PLANS.map((p) => (
            <div key={p.name} className="flex flex-col bg-surface p-7">
              <h2 className="text-lg font-semibold text-ink">{p.name}</h2>
              <p className="mt-4 flex items-baseline gap-2">
                <span className="text-4xl font-semibold tracking-tight text-ink">{p.price}</span>
                {p.per && <span className="text-muted">{p.per}</span>}
              </p>
              <p className="mt-3 text-[15px] leading-relaxed text-muted">{p.for}</p>
              <ul className="mt-6 space-y-2 text-[15px] text-ink-2">
                {p.items.map((i) => (
                  <li key={i} className="border-t border-line pt-2">
                    {i}
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </div>
      </section>

      <Section title="The arithmetic we will test." intro={<p>A worked example, not a quote. The saving only exists if quality on those tasks holds, and measuring that is the product.</p>}>
        <div data-anim="rise">
          <ShareCalculator />
        </div>
        <p data-anim="rise" className="mt-10 max-w-[52rem] text-[clamp(1.25rem,2.2vw,1.75rem)] leading-snug font-medium tracking-tight text-ink">
          Only if it passes. Each task is evaluated on your own data first, and a task the owned model has not passed stays where it is.
        </p>
        <div className="mt-8">
          <Link href="/company#pilot" className="btn bg-ink text-paper hover:bg-ink-2">
            Start a pilot
          </Link>
        </div>
      </Section>
      <PageMotion />
    </>
  );
}
