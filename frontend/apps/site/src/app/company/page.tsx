import type { Metadata } from "next";
import { PageIntro, Section } from "@/components/page-intro";
import { SITE } from "@/lib/site";

export const metadata: Metadata = { title: "Company" };

const RULES = [
  ["Never fake a pass.", "No evidence, stale evidence, too few samples or an unverifiable report is inconclusive."],
  ["Fail closed.", "A request no eligible model can serve is refused, not downgraded or sent outside."],
  ["Keep content out of the audit trail.", "The ledger records decisions, sizes and costs, never prompts or completions."],
  ["Keep the engines independent.", "Intelligence OS reads what the engines produce and drives their command lines. It does not fork them."],
  ["Local first.", "One binary and one file on your machine. Team features build on top."],
  ["Back every claim.", "Each claim in the documentation is covered by a test or a recorded run."],
];

const FIT = ["Already spends meaningfully on AI inference", "Runs a few recurring, well-defined AI workflows", "Has data it would rather keep in-house", "Owns some hardware: a few workstations or a spare server is enough"];

export default function Company() {
  return (
    <>
      <PageIntro title="Companies should own their AI.">
        <p>
          They should be able to run and improve it on hardware they control, without renting all of their intelligence from a frontier API, and with proof that it works. We build the open engines and the control plane that make that practical.
        </p>
      </PageIntro>

      <Section tinted title="How we work.">
        <dl className="grid gap-x-12 gap-y-8 md:grid-cols-2 lg:grid-cols-3">
          {RULES.map(([r, t]) => (
            <div key={r}>
              <dt className="text-lg font-semibold text-ink">{r}</dt>
              <dd className="mt-2 text-[15px] leading-relaxed text-muted">{t}</dd>
            </div>
          ))}
        </dl>
      </Section>

      <section id="pilot" className="mx-auto max-w-[1200px] scroll-mt-20 px-5 py-20 sm:px-8">
        <div className="grid gap-12 lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
          <div>
            <h2 className="headline">Start a pilot.</h2>
            <p className="lede mt-5">One workflow, evaluated on your data, deployed on your hardware if it passes, and a report of what changed. We are looking for a small number of first customers.</p>
            <h3 className="mt-10 font-semibold text-ink">A good fit if your team</h3>
            <ul className="mt-3 space-y-2 text-[17px] text-ink-2">
              {FIT.map((f) => (
                <li key={f} className="border-t border-line pt-2">
                  {f}
                </li>
              ))}
            </ul>
          </div>
          <div className="self-start rounded-panel border border-line-strong bg-surface p-7">
            <h3 className="text-lg font-semibold text-ink">Get in touch</h3>
            {SITE.contactEmail ? (
              <>
                <p className="mt-2 text-[15px] text-muted">Tell us the workflow, roughly how many requests a month, and what hardware you have.</p>
                <a href={`mailto:${SITE.contactEmail}?subject=Pilot`} className="mt-6 inline-block rounded-control bg-ink px-5 py-3 font-medium text-paper hover:bg-ink-2">
                  Email {SITE.contactEmail}
                </a>
              </>
            ) : (
              <p className="mt-2 text-[15px] text-muted">The pilot contact address is published at launch. Until then, follow the open-source engines on GitHub.</p>
            )}
          </div>
        </div>
      </section>
    </>
  );
}
