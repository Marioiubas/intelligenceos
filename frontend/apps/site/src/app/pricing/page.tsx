import type { Metadata } from "next";
import Link from "next/link";
import { PageIntro, Section } from "@/components/page-intro";
import { PageMotion } from "@/components/page-motion";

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
      <PageIntro title="Nothing is for sale yet.">
        <p>
          We start with pilots, delivered by hand, at €100 to €300 a month for a team. The plans below are the prices we expect to test, not a price list. We will change them once pilots show what customers actually pay for.
        </p>
      </PageIntro>

      <section className="mx-auto max-w-[1200px] px-5 sm:px-8">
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
        <div data-anim="stagger" className="grid gap-6 md:grid-cols-3">
          <div className="rounded-panel border border-line p-6">
            <div className="text-sm text-muted">Today</div>
            <div className="mt-2 text-3xl font-semibold tracking-tight text-ink">
              <span data-anim="count" data-to="20000" data-prefix="$" data-grouped>
                $20,000
              </span>
            </div>
            <p className="mt-2 text-[15px] text-muted">1,000,000 requests a month at $0.020 each, all rented.</p>
          </div>
          <div className="rounded-panel border border-line p-6">
            <div className="text-sm text-muted">If 80% move to an owned model</div>
            <div className="mt-2 text-3xl font-semibold tracking-tight text-ink">
              <span data-anim="count" data-to="7400" data-prefix="$" data-grouped data-delay="250">
                $7,400
              </span>
            </div>
            <p className="mt-2 text-[15px] text-muted">800,000 at $0.003, 200,000 still at $0.020, plus $1,000 of fixed infrastructure.</p>
          </div>
          <div className="rounded-panel border border-ink p-6">
            <div className="text-sm text-muted">Only if</div>
            <div className="mt-2 text-3xl font-semibold tracking-tight text-ink">It passes</div>
            <p className="mt-2 text-[15px] text-muted">Each task is evaluated on your own data first. A task the owned model has not passed stays where it is.</p>
          </div>
        </div>
        <div className="mt-12">
          <Link href="/company#pilot" className="rounded-control bg-ink px-5 py-3 font-medium text-paper hover:bg-ink-2">
            Start a pilot
          </Link>
        </div>
      </Section>
      <PageMotion />
    </>
  );
}
