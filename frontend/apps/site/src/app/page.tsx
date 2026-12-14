import { BRAND, CAPABILITIES, ENGINES } from "@intelos/brand";
import Link from "next/link";
import { DecisionReplay } from "@/components/decision-replay";
import { GatewayField } from "@/components/gateway-field";
import { EngineHub } from "@/components/engine-hub";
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

// From the recorded order-extraction run (see /platform#recorded-runs).
const PROOF = [
  { value: 0.98, decimals: 3, label: "json_fields score on held-out orders" },
  { value: 0.95, decimals: 3, label: "Lower end of its 95% interval" },
  { value: 0.8, decimals: 2, label: "The bar it had to clear" },
  { value: 200, decimals: 0, label: "Samples behind the result" },
];

export default function Home() {
  return (
    <>
      <section data-anim-hero className="relative isolate overflow-hidden">
        <div
          aria-hidden="true"
          className="absolute inset-0 -z-10 [background-image:radial-gradient(var(--line-strong)_1px,transparent_1px)] [background-size:24px_24px] opacity-60 [mask-image:radial-gradient(ellipse_75%_65%_at_50%_35%,black,transparent)]"
        />
        <div className="mx-auto max-w-[1200px] px-5 pt-14 sm:px-8 lg:pt-20">
          <h1 data-anim="words" className="display-xl max-w-[20ch] text-ink">
            Your AI, on your hardware, with evidence.
          </h1>
          <div className="mt-8 grid gap-8 lg:grid-cols-[minmax(0,1fr)_auto] lg:items-end">
            <p data-anim="rise" data-delay="500" className="lede max-w-[36rem]">
              {BRAND.name} runs open models on the computers you already own, measures them on your own tasks, and enforces where each class of data may go. When no model has earned a request, it is refused, not quietly sent somewhere else.
            </p>
            <div data-anim="stagger" data-delay="700" className="flex flex-wrap gap-3 lg:justify-end">
              <Link href="/company#pilot" className="rounded-control bg-ink px-5 py-3 font-medium text-paper hover:bg-ink-2">
                Start a pilot
              </Link>
              <Link href="/platform" className="rounded-control border border-line-strong bg-paper px-5 py-3 font-medium text-ink hover:border-ink">
                How it works
              </Link>
            </div>
          </div>
        </div>
        <div className="mx-auto max-w-[1200px] px-5 pt-16 pb-20 sm:px-8 lg:pt-20">
          <GatewayField />
        </div>
      </section>

      <section className="border-t border-line">
        <div className="mx-auto grid max-w-[1200px] gap-12 px-5 py-24 sm:px-8 lg:grid-cols-[minmax(0,0.85fr)_minmax(0,1.15fr)] lg:items-center">
          <div>
            <h2 data-anim="words" className="headline">Watch one real request get routed.</h2>
            <p data-anim="rise" className="lede mt-5 max-w-[30rem]">
              A restricted order arrives. Policy closes the outside lanes, evidence decides the model, and your own machine answers. This is a replay of a recorded run, not an animation of one.
            </p>
            <dl data-anim="stagger" className="mt-10 grid max-w-[30rem] grid-cols-2 gap-x-8 gap-y-7">
              {PROOF.map((p) => (
                <div key={p.label} className="flex flex-col-reverse justify-end border-t border-line pt-4">
                  <dt className="mt-2 text-[14px] leading-snug text-muted">{p.label}</dt>
                  <dd className="font-mono text-[clamp(1.6rem,3vw,2.25rem)] leading-none tracking-tight text-ink">
                    <span data-anim="count" data-to={p.value} data-decimals={p.decimals}>
                      {p.value.toFixed(p.decimals)}
                    </span>
                  </dd>
                </div>
              ))}
            </dl>
            <p data-anim="rise" className="mt-8 max-w-[30rem] text-[15px] text-muted">
              Or{" "}
              <a href={SITE.demoUrl} className="text-ink underline decoration-line-strong underline-offset-4 hover:decoration-ink">
                try the Studio
              </a>{" "}
              on demonstration data, no sign-up.
            </p>
          </div>
          <div data-anim="rise" data-replay>
            <DecisionReplay />
          </div>
        </div>
      </section>

      <section className="border-y border-line bg-surface">
        <div className="mx-auto max-w-[1200px] px-5 py-20 sm:px-8">
          <h2 data-anim="words" className="headline max-w-[22ch]">Most company AI is rented, and little of it is measured.</h2>
          <dl data-anim="stagger" className="mt-12 grid gap-x-10 gap-y-8 sm:grid-cols-2 lg:grid-cols-4">
            {PROBLEMS.map((p) => (
              <div key={p.title} className="relative pt-5">
                <span data-anim="draw" aria-hidden="true" className="absolute inset-x-0 top-0 h-px bg-line-strong" />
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
            <h2 data-anim="words" className="headline">Independent engines, one workspace.</h2>
            <p className="lede">Fabric, Forma, Evidence and Boundary are built on open-source engines that are useful on their own. Trust (AegisQ) stays private until it has been independently reviewed. Studio ties them together with a model registry, an evaluating gateway and one tamper-evident ledger.</p>
          </div>
          <div className="mt-16 mb-14">
            <EngineHub />
          </div>
          <div data-anim="stagger" className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
            {ENGINES.map((e) => (
              <Spotlight key={e.id}>
                <div className="flex items-baseline justify-between gap-4">
                  <h3 className="text-xl font-semibold text-ink">{e.capability}</h3>
                  <span className="text-sm text-faint">{e.name}</span>
                </div>
                <p className="mt-2 text-[15px] leading-relaxed text-muted">{e.job}.</p>
                {e.repo ? (
                  <a href={e.repo} className="mt-4 inline-block text-[15px] text-ink underline decoration-line-strong underline-offset-4 hover:decoration-ink">
                    Source on GitHub · {e.license}
                  </a>
                ) : (
                  <p className="mt-4 text-[15px] text-faint">Source opens after independent review.</p>
                )}
              </Spotlight>
            ))}
          </div>
          <p className="mt-10 max-w-[44rem] text-[15px] text-muted">
            {BRAND.research} also works on{" "}
            {CAPABILITIES.filter((c) => c.maturity === "research").map((c, k, all) => (
              <span key={c.id}>
                <span className="text-ink">{c.name}</span> ({c.outcome.charAt(0).toLowerCase() + c.outcome.slice(1)}){k < all.length - 1 ? " and " : ""}
              </span>
            ))}
            . Neither is part of the product until it is validated.
          </p>
        </div>
      </section>

      <section className="mx-auto max-w-[1200px] px-5 py-24 sm:px-8" aria-labelledby="pilot-h">
        <h2 id="pilot-h" data-anim="words" className="headline max-w-[24ch]">
          The first engagement is a pilot, done by hand.
        </h2>
        <ol data-anim="stagger" className="mt-12 grid gap-8 md:grid-cols-2 lg:grid-cols-4">
          {PILOT.map((s, i) => (
            <li key={s.title} className="relative border-t-2 border-line pt-5">
              <span data-anim="draw" data-delay={String(200 + i * 260)} aria-hidden="true" className="absolute inset-x-0 -top-0.5 h-0.5 bg-ink" />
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
