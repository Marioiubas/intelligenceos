import type { Metadata } from "next";
import { PageIntro, Section } from "@/components/page-intro";
import { PilotForm } from "@/components/pilot-form";
import { Timeline } from "@/components/timeline";
import { SITE } from "@/lib/site";
import { PageMotion } from "@/components/page-motion";

export const metadata: Metadata = { title: "Company" };

const RULES = [
  ["Never fake a pass.", "No evidence, stale evidence, too few samples or an unverifiable report is inconclusive."],
  ["Fail closed.", "A request no eligible model can serve is refused, not downgraded or sent outside."],
  ["Keep content out of the audit trail.", "The ledger records decisions, sizes and costs, never prompts or completions."],
  ["Keep the engines independent.", "Studio reads what the engines produce and drives their command lines. It does not fork them."],
  ["Local first.", "One binary and one file on your machine. Team features build on top."],
  ["Say where claims stop.", "Claims in the documentation are backed by a test or a recorded run, and each one states its limits."],
];

/** Dated from the repository history; "Next" items are plans, not dates. */
const PROGRESS = [
  { when: "8 Dec 2026", what: "Evidence ledger, model registry, evaluations, the gateway and deployments: the first end-to-end slice." },
  { when: "8 Dec 2026", what: "Approved, optionally signed policy. The gateway serves only what a person approved." },
  { when: "8 Dec 2026", what: "Fine-tuning with NeuralSurgeon checks, promoted only on a significant measured improvement." },
  { when: "13 Dec 2026", what: "Evaluations sharded across ComputeMesh workers on Linux and macOS." },
  { when: "13 Dec 2026", what: "The Studio client app, in private preview, and this website." },
];

const NEXT = [
  "An open-weight model against a frontier API on the same business task, compared on cost per correct answer.",
  "Starting training and deployments from the Studio, with live ComputeMesh worker and job status.",
  "Independent review of AegisQ. Its source and protections stay closed until then.",
];

const FIT = ["Already spends meaningfully on AI inference", "Runs a few recurring, well-defined AI workflows", "Has data it would rather keep in-house", "Owns some hardware: a few workstations or a spare server is enough"];

export default function Company() {
  const f = SITE.founder;
  return (
    <>
      <PageIntro title="Companies should own their AI." mark={[50, 50]}>
        <p>
          They should be able to run and improve it on hardware they control, without renting all of their intelligence from a frontier API, and with measurements that show whether it works. We build the engines and the control plane that make that practical.
        </p>
      </PageIntro>

      <Section tinted title="How we work.">
        <dl>
          {RULES.map(([r, t]) => (
            <div key={r} className="relative grid gap-x-12 gap-y-2 py-7 md:grid-cols-[minmax(0,1.1fr)_minmax(0,1fr)] md:items-baseline">
              <span data-anim="draw" aria-hidden="true" className="absolute inset-x-0 top-0 h-px bg-line-strong" />
              <dt data-anim="rise" className="text-[clamp(1.5rem,3vw,2.25rem)] leading-tight font-medium tracking-[-0.04em] text-ink">{r}</dt>
              <dd data-anim="rise" data-delay="70" className="max-w-[34rem] text-[16px] leading-relaxed text-muted">{t}</dd>
            </div>
          ))}
        </dl>
      </Section>

      <Section title="Where it stands." intro={<p>Early: the core works end to end on recorded runs, nothing is sold yet, and the first pilots are done by hand.</p>}>
        <Timeline
          data={[
            ...Object.entries(Object.groupBy(PROGRESS, (p) => p.when)).map(([when, items]) => ({
              title: when,
              content: (
                <ul data-anim="stagger" className="space-y-3">
                  {(items ?? []).map((p) => (
                    <li key={p.what} className="rounded-panel border border-line bg-surface px-5 py-4 text-[16px] leading-relaxed text-ink">
                      {p.what}
                    </li>
                  ))}
                </ul>
              ),
            })),
            {
              title: "Next",
              content: (
                <ul data-anim="stagger" className="space-y-3">
                  {NEXT.map((n) => (
                    <li key={n} className="rounded-panel border border-dashed border-line-strong px-5 py-4 text-[16px] leading-relaxed text-ink-2">
                      {n}
                    </li>
                  ))}
                </ul>
              ),
            },
          ]}
        />
      </Section>

      {f && (
        <Section tinted title="Who builds it.">
          <div className="max-w-[40rem]">
            <h3 className="text-xl font-semibold text-ink">{f.name}</h3>
            <p className="text-muted">{f.role}</p>
            <p className="mt-4 text-[17px] leading-relaxed text-ink-2">{f.bio}</p>
            {f.links && (
              <ul className="mt-4 flex flex-wrap gap-x-6 gap-y-2">
                {f.links.map((l) => (
                  <li key={l.href}>
                    <a href={l.href} className="text-ink underline decoration-line-strong underline-offset-4 hover:decoration-ink">
                      {l.label}
                    </a>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </Section>
      )}

      <section id="pilot" className={`scroll-mt-20 ${f ? "" : "border-t border-line bg-surface"}`}>
        <div className="wrap grid gap-12 py-20 lg:py-28 lg:grid-cols-[minmax(0,0.9fr)_minmax(0,1.1fr)]">
          <div>
            <h2 data-anim="words" className="headline">Start a pilot.</h2>
            <p className="lede mt-5">One workflow, evaluated on your data, deployed on your hardware if it passes, and a report of what changed. We are looking for a small number of first customers.</p>
            <h3 className="mt-10 font-semibold text-ink">A good fit if your team</h3>
            <ul className="mt-3 space-y-2 text-[17px] text-ink-2">
              {FIT.map((x) => (
                <li key={x} className="border-t border-line pt-2">
                  {x}
                </li>
              ))}
            </ul>
          </div>
          <div className="self-start rounded-panel border border-line-strong bg-paper p-6 sm:p-8">
            <PilotForm />
          </div>
        </div>
      </section>
      <PageMotion />
    </>
  );
}
