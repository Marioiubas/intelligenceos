import { ENGINES } from "@intelos/brand";
import Link from "next/link";
import { DecisionReplay } from "@/components/decision-replay";
import { HeroBackdrop } from "@/components/hero-backdrop";
import { Spotlight } from "@/components/spotlight";
import { Interval } from "@/components/interval";
import { SITE } from "@/lib/site";
import { PageMotion } from "@/components/page-motion";

const PROBLEMS = [
  { title: "Cost", text: "Every request is rented at frontier prices, even when a small open model would do the job." },
  { title: "Data", text: "Restricted data either goes to an outside API, or the workflow does without AI." },
  { title: "Dependence", text: "Prompts, evaluations and fine-tunes are tied to one vendor's model." },
  { title: "Evidence", text: "Nobody can say, with measurements, whether the cheaper or private model is good enough." },
];

const PILOT = [
  { title: "Pick one workflow", text: "A recurring, well-defined task with real volume: ticket routing, order extraction, document review." },
  { title: "Measure on your data", text: "Evaluate open models against the API you use today, on a held-out set from your own records." },
  { title: "Deploy the winner on your hardware", text: "Only if it passes. The gateway then serves it, and refuses to send restricted data anywhere else." },
  { title: "Report what changed", text: "Share of traffic on your hardware, provider spend and the evidence behind every decision." },
];

export default function Home() {
  return (
    <>
      <section data-anim-hero className="relative isolate">
      <HeroBackdrop />
      <div className="mx-auto grid max-w-[1200px] gap-12 px-5 pt-16 pb-20 sm:px-8 lg:grid-cols-[minmax(0,1.05fr)_minmax(0,1fr)] lg:items-center lg:pt-24">
        <div>
          <h1 data-anim="words" className="display text-ink">
            Your AI, on your hardware, with evidence.
          </h1>
          <p data-anim="rise" data-delay="450" className="lede mt-7 max-w-[34rem]">
            Intelligence OS runs open models on the computers you already own, measures them on your own tasks, and enforces where each class of data may go. When no model has earned a request, it is refused, not quietly sent somewhere else.
          </p>
          <div data-anim="stagger" data-delay="650" className="mt-9 flex flex-wrap gap-3">
            <Link href="/company#pilot" className="rounded-control bg-ink px-5 py-3 font-medium text-paper hover:bg-ink-2">
              Start a pilot
            </Link>
            <Link href="/platform" className="rounded-control border border-line-strong px-5 py-3 font-medium text-ink hover:border-ink">
              How it works
            </Link>
          </div>
          <p data-anim="rise" data-delay="850" className="mt-5 text-[15px] text-muted">
            Or{" "}
            <a href={SITE.demoUrl} className="text-ink underline decoration-line-strong underline-offset-4 hover:decoration-ink">
              try the Studio
            </a>{" "}
            on demonstration data, no sign-up.
          </p>
        </div>
        <div data-anim="rise" data-delay="300">
          <DecisionReplay />
        </div>
      </div>
      </section>

      <section className="border-y border-line bg-surface">
        <div className="mx-auto max-w-[1200px] px-5 py-20 sm:px-8">
          <h2 data-anim="words" className="headline max-w-[22ch]">Most company AI is rented, and little of it is measured.</h2>
          <dl data-anim="stagger" className="mt-12 grid gap-x-10 gap-y-8 sm:grid-cols-2 lg:grid-cols-4">
            {PROBLEMS.map((p) => (
              <div key={p.title}>
                <dt className="text-lg font-semibold text-ink">{p.title}</dt>
                <dd className="mt-2 text-[15px] leading-relaxed text-muted">{p.text}</dd>
              </div>
            ))}
          </dl>
        </div>
      </section>

      <section className="mx-auto grid max-w-[1200px] gap-12 px-5 py-24 sm:px-8 lg:grid-cols-[minmax(0,0.9fr)_minmax(0,1.1fr)]">
        <div>
          <h2 data-anim="words" className="headline">A pass has to be earned.</h2>
          <p className="lede mt-5 max-w-[32rem]">
            A model is allowed to serve a task only when the lower end of its confidence interval clears your bar, on enough of your own examples. Too few samples, stale evidence or an unverifiable report is inconclusive, never a pass.
          </p>
          <p className="mt-5 max-w-[32rem] text-[15px] text-muted">The three results below are illustrations of the rule. The one in the replay above is a recorded run; <Link href="/platform#recorded-runs" className="text-ink underline decoration-line-strong underline-offset-4 hover:decoration-ink">see how it was measured</Link>.</p>
        </div>
        <div data-anim="rise" className="space-y-7 rounded-panel border border-line bg-surface p-6 sm:p-8">
          <Interval verdict="pass" score={0.91} low={0.87} high={0.94} n={400} label="Pass" text="The whole interval sits above the bar. Deployable." />
          <Interval verdict="inconclusive" score={0.88} low={0.79} high={0.94} n={60} label="Inconclusive" text="Probably good enough, but the interval still crosses the bar. Measure more." />
          <Interval verdict="fail" score={0.71} low={0.66} high={0.76} n={300} label="Fail" text="Even the optimistic end is below the bar. Not served for this task." />
        </div>
      </section>

      <section className="border-y border-line bg-surface">
        <div className="mx-auto max-w-[1200px] px-5 py-24 sm:px-8">
          <div className="grid gap-6 lg:grid-cols-[minmax(0,0.9fr)_minmax(0,1.1fr)]">
            <h2 data-anim="words" className="headline">Four engines, one control plane.</h2>
            <p className="lede">ComputeMesh, NeuralSurgeon and CodeProof are open source and useful on their own. AegisQ stays private until it has been independently reviewed. Intelligence OS ties them together with a model registry, an evaluating gateway and one tamper-evident ledger.</p>
          </div>
          <div data-anim="stagger" className="mt-12 grid gap-4 sm:grid-cols-2">
            {ENGINES.map((e) => (
              <Spotlight key={e.id}>
                <div className="flex items-baseline justify-between gap-4">
                  <h3 className="text-xl font-semibold text-ink">{e.name}</h3>
                  <span className="text-sm text-faint">{e.license}</span>
                </div>
                <p className="mt-2 text-[15px] leading-relaxed text-muted">{e.job}.</p>
                {e.repo ? (
                  <a href={e.repo} className="mt-4 inline-block text-[15px] text-ink underline decoration-line-strong underline-offset-4 hover:decoration-ink">
                    Source on GitHub
                  </a>
                ) : (
                  <p className="mt-4 text-[15px] text-faint">Source opens after independent review.</p>
                )}
              </Spotlight>
            ))}
          </div>
        </div>
      </section>

      <section className="mx-auto max-w-[1200px] px-5 py-24 sm:px-8" aria-labelledby="pilot-h">
        <h2 id="pilot-h" data-anim="words" className="headline max-w-[24ch]">
          The first engagement is a pilot, done by hand.
        </h2>
        <ol data-anim="stagger" className="mt-12 grid gap-8 md:grid-cols-2 lg:grid-cols-4">
          {PILOT.map((s, i) => (
            <li key={s.title} className="border-t-2 border-ink pt-5">
              <span className="font-mono text-sm text-muted">{i + 1}</span>
              <h3 className="mt-2 text-lg font-semibold text-ink">{s.title}</h3>
              <p className="mt-2 text-[15px] leading-relaxed text-muted">{s.text}</p>
            </li>
          ))}
        </ol>
        <div className="mt-14 flex flex-wrap items-center gap-x-6 gap-y-3">
          <Link href="/company#pilot" className="rounded-control bg-ink px-5 py-3 font-medium text-paper hover:bg-ink-2">
            Start a pilot
          </Link>
          <Link href="/pricing" className="text-ink underline decoration-line-strong underline-offset-4 hover:decoration-ink">
            What a pilot costs
          </Link>
        </div>
      </section>
      <PageMotion />
    </>
  );
}
