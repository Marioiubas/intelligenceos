import type { Metadata } from "next";
import { PageIntro, Section } from "@/components/page-intro";
import { PageMotion } from "@/components/page-motion";

export const metadata: Metadata = { title: "Security" };

const ENFORCED = [
  ["Restricted data sent to an outside API", "The data class allows only certain locations. Forcing an external model returns 403, and the refusal is recorded."],
  ["A model with no evidence serving a task", "Task requests need a passing, fresh evaluation of the same pinned weights, or they are refused."],
  ["Evaluating on a swapped dataset", "The dataset's digest is pinned; evaluation refuses a mismatch, and later edits make the result stale."],
  ["A client stealing the provider key", "The client's credentials are never forwarded. Provider keys stay in the gateway's environment."],
  ["The policy quietly edited", "The gateway will not start until the current policy is approved, and approvals can be required to carry a trusted signature."],
  ["Audit records edited afterwards", "The ledger is hash-chained and append-only; intelos verify recomputes the chain."],
];

const NOT = [
  "The gateway is not a network boundary. Code that calls an external API directly bypasses it; pair it with egress firewall rules.",
  "The data class is declared by the caller, not detected. Content classification is not implemented, so the default class is confidential.",
  "“Owned” is a configuration label. A misconfigured provider address defeats the policy.",
  "A passing evaluation means the model clears the bar on that dataset at that confidence. A dataset that does not represent real traffic gives a misleading pass.",
  "There is no rate limiting or per-client quota yet.",
];

export default function Security() {
  return (
    <>
      <PageIntro title="What we enforce, and what we don't." mark={[80, 80]}>
        <p>Security claims are only useful if their limits are written down. This page lists both, from the threat model that ships with the code. Each item under Enforced today is covered by a test in the repository; tests show the behaviour, not the absence of every bypass.</p>
      </PageIntro>

      <Section tinted title="Enforced today">
        <dl>
          {ENFORCED.map(([threat, how]) => (
            <div key={threat} className="relative grid items-start gap-x-10 gap-y-3 py-8 md:grid-cols-[88px_minmax(0,0.9fr)_minmax(0,1.1fr)]">
              <span data-anim="draw" aria-hidden="true" className="absolute inset-x-0 top-0 h-px bg-line-strong" />
              <span data-anim="stop" aria-hidden="true" className="gate-glyph">
                <span data-part="wire" />
                <span data-part="gate" />
                <span data-part="request" />
              </span>
              <dt className="text-xl leading-snug font-medium tracking-tight text-ink">{threat}</dt>
              <dd className="max-w-[36rem] text-[16px] leading-relaxed text-muted">{how}</dd>
            </div>
          ))}
        </dl>
      </Section>

      <Section title="Not guaranteed">
        <ul data-anim="stagger" className="grid gap-x-16 gap-y-8 md:grid-cols-2">
          {NOT.map((n) => (
            <li key={n} className="grid grid-cols-[14px_minmax(0,1fr)] gap-5 text-[17px] leading-relaxed text-ink-2">
              <span aria-hidden="true" className="loc-external mt-1.5 size-3.5 rounded-[3px] text-ink" />
              {n}
            </li>
          ))}
        </ul>
      </Section>

      <Section
        tinted
        title="AegisQ is under review."
        intro={
          <p>
            AegisQ inventories where your systems use cryptography and what to migrate first as quantum computing matures. The scanner exists. It produces a starting inventory to verify, not an audit, and a clean scan does not prove that nothing is there.
          </p>
        }
      >
        <div data-anim="stagger" className="grid gap-6 md:grid-cols-2">
          <div className="rounded-panel border border-line bg-paper p-6">
            <h3 className="font-semibold text-ink">Available as a scanner</h3>
            <p className="mt-2 text-[15px] leading-relaxed text-muted">Cryptographic inventory of code, configuration and certificates; key-exchange checks of endpoints you allow; migration deadlines from policy packs that have not been independently reviewed.</p>
          </div>
          <div className="rounded-panel border border-fail/40 bg-paper p-6">
            <h3 className="font-semibold text-fail">Designed, not built</h3>
            <p className="mt-2 text-[15px] leading-relaxed text-muted">A privacy gateway, a signed audit ledger and a key vault. None of them is operational, and none should be relied on as a protection. They wait for independent human review of the design, the implementation and the cryptography.</p>
          </div>
        </div>
        <p className="mt-8 max-w-[46rem] text-[15px] text-muted">No independent human review of AegisQ is recorded yet. Its source opens once one is.</p>
      </Section>

      <Section title="Reporting a vulnerability.">
        <p className="max-w-[46rem] text-[17px] leading-relaxed text-ink-2">
          The open-source engines each publish a security policy in their repository. For Noetform itself, use the form on the company page and say it is a security report, until a dedicated address is published.
        </p>
      </Section>
      <PageMotion />
    </>
  );
}
