import { BRAND, CAPABILITIES, ENGINES } from "@intelos/brand";
import Link from "next/link";
import { DecisionReplay } from "@/components/decision-replay";
import { EarnAPass } from "@/components/earn-a-pass";
import { EngineGlyph } from "@/components/engine-glyph";
import { MarkStage } from "@/components/mark-stage";
import { SITE } from "@/lib/site";
import { PageMotion } from "@/components/page-motion";

// Cost, data, dependence, evidence: one sentence each.
const PROBLEMS = [
  "Every request is rented at frontier prices, even when a small open model would do the job.",
  "Restricted data either goes to an outside API, or the workflow does without AI.",
  "Prompts, evaluations and fine-tunes are tied to one vendor's model.",
  "And nobody can say, with measurements, whether the cheaper or private model is good enough.",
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
      <section data-anim-hero className="px-3 pt-3 pb-20 sm:px-5 sm:pt-5 lg:pb-28">
        <div className="mx-auto max-w-[1680px]">
          <MarkStage
            title="Your AI, on your hardware, with evidence."
            lede={`${BRAND.name} runs open models on the computers you already own, measures them on your own tasks, and enforces where each class of data may go. When no model has earned a request, it is refused, not quietly sent somewhere else.`}
          />
        </div>
      </section>

      <section className="border-t border-line bg-surface">
        <div className="wrap py-24 lg:py-40">
          <h2 className="text-[17px] text-muted">Most company AI is rented, and little of it is measured.</h2>
          <div data-anim="read" className="mt-8 max-w-[34ch] text-[clamp(1.75rem,4.3vw,3.75rem)] leading-[1.12] font-medium tracking-[-0.045em] text-ink">
            {PROBLEMS.join(" ")}
          </div>
        </div>
      </section>

      <section className="border-t border-line">
        <div className="wrap grid gap-12 py-24 lg:grid-cols-[minmax(0,0.85fr)_minmax(0,1.15fr)] lg:items-center lg:gap-20 lg:py-32">
          <div>
            <h2 data-anim="words" className="headline">Watch one real request get routed.</h2>
            <p data-anim="rise" className="lede mt-6 max-w-[30rem]">
              A restricted order arrives. Policy closes the outside lanes, evidence decides the model, and your own machine answers. This is a replay of a recorded run, not an animation of one.
            </p>
            <dl data-anim="stagger" className="mt-10 grid max-w-[30rem] grid-cols-2 gap-x-8 gap-y-7">
              {PROOF.map((p) => (
                <div key={p.label} className="flex flex-col-reverse justify-end border-t border-line-strong pt-4">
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
              Or <a href={SITE.demoUrl} className="link">try the Studio</a> on demonstration data, no sign-up.
            </p>
          </div>
          <div className="dots -mx-5 px-5 py-8 sm:mx-0 sm:p-10">
            <div data-anim="rise" data-replay>
              <DecisionReplay />
            </div>
          </div>
        </div>
      </section>

      <section className="border-t border-line">
        <div className="wrap py-24 lg:py-32">
          <h2 data-anim="words" className="headline max-w-[14ch]">A pass has to be earned.</h2>
          <div className="mt-6 grid gap-x-12 gap-y-5 lg:grid-cols-2">
            <p data-anim="rise" className="lede">
              A model is allowed to serve a task only when the lower end of its confidence interval clears your bar, on enough of your own examples. Too few samples, stale evidence or an unverifiable report is inconclusive, never a pass.
            </p>
            <p data-anim="rise" className="max-w-[26rem] self-end text-[15px] text-muted lg:justify-self-end">
              Move the sliders and try to earn one. It applies the same rule the engine does.{" "}
              <Link href="/platform#recorded-runs" className="link">See the recorded runs</Link>
            </p>
          </div>
          <div data-anim="rise" className="mt-12">
            <EarnAPass />
          </div>
        </div>
      </section>

      <section className="border-t border-line bg-surface">
        <div className="wrap py-24 lg:py-32">
          <div className="grid gap-6 lg:grid-cols-[minmax(0,0.9fr)_minmax(0,1.1fr)]">
            <h2 data-anim="words" className="headline">Independent engines, one workspace.</h2>
            <p data-anim="rise" className="lede">Fabric, Forma, Evidence and Boundary are built on open-source engines that are useful on their own. Trust (AegisQ) stays private until it has been independently reviewed. Studio ties them together with a model registry, an evaluating gateway and one tamper-evident ledger.</p>
          </div>
          <ul className="mt-16">
            {ENGINES.map((e) => (
              <li key={e.id} className="relative grid items-center gap-x-10 gap-y-4 py-8 md:grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)_210px] lg:py-10">
                <span data-anim="draw" aria-hidden="true" className="absolute inset-x-0 top-0 h-px bg-line-strong" />
                <div data-anim="rise">
                  <h3 className={`text-[clamp(2.25rem,5vw,4rem)] leading-none font-medium tracking-[-0.055em] ${e.repo ? "text-ink" : "text-muted"}`}>{e.capability}</h3>
                </div>
                <div data-anim="rise" data-delay="80">
                  <p className="max-w-[30rem] text-[17px] leading-relaxed text-ink-2">{e.job}.</p>
                  <p className="mt-2 text-[15px] text-muted">
                    {e.repo ? (
                      <>
                        <a href={e.repo} className="link">{e.name} on GitHub</a>, {e.license}
                      </>
                    ) : (
                      <>{e.name}. Source opens after independent review.</>
                    )}
                  </p>
                </div>
                <div className="order-first md:order-none md:justify-self-end">
                  <EngineGlyph id={e.id} />
                </div>
              </li>
            ))}
          </ul>
          <p className="border-t border-line-strong pt-8 text-[15px] text-muted">
            <span className="block max-w-[46rem]">
              {BRAND.research} also works on{" "}
              {CAPABILITIES.filter((c) => c.maturity === "research").map((c, k, all) => (
                <span key={c.id}>
                  <span className="text-ink">{c.name}</span> ({c.outcome.charAt(0).toLowerCase() + c.outcome.slice(1)}){k < all.length - 1 ? " and " : ""}
                </span>
              ))}
              . Neither is part of the product until it is validated.
            </span>
          </p>
        </div>
      </section>

      <section className="border-t border-line px-3 py-3 sm:px-5 sm:py-5" aria-labelledby="pilot-h">
        <div className="on-ink mx-auto max-w-[1680px] rounded-[14px] px-5 py-16 sm:px-11 lg:py-24">
          <h2 id="pilot-h" data-anim="words" className="display-xl max-w-[15ch]">
            The first engagement is a pilot, done by hand.
          </h2>
          <div className="relative mt-16 lg:mt-24">
            <div aria-hidden="true" className="absolute inset-x-0 top-0 hidden h-0.5 bg-paper/20 lg:block">
              <span data-anim="track" className="block size-full bg-paper" />
            </div>
            <ol data-anim="stagger" className="grid gap-x-10 gap-y-10 md:grid-cols-2 lg:grid-cols-4 lg:pt-7">
              {PILOT.map((s, i) => (
                <li key={s.title} className="border-t border-paper/25 pt-5 lg:border-0 lg:pt-0">
                  <h3 className="text-xl font-medium tracking-tight">
                    <span className="mr-2 font-mono text-[15px] text-paper/60">{i + 1}</span>
                    {s.title}
                  </h3>
                  <p className="mt-3 text-[16px] leading-relaxed text-paper/75">{s.text}</p>
                </li>
              ))}
            </ol>
          </div>
          <div className="mt-14 flex flex-wrap gap-3">
            <Link href="/company#pilot" className="btn bg-paper text-ink hover:bg-paper/85">
              Start a pilot
            </Link>
            <Link href="/pricing" className="btn border border-paper/35 text-paper hover:border-paper">
              What a pilot costs
            </Link>
          </div>
        </div>
      </section>
      <PageMotion />
    </>
  );
}
