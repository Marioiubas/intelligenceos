import type { Metadata } from "next";
import { CodeBlock, PageIntro, Section } from "@/components/page-intro";
import { Interval } from "@/components/interval";
import { PageMotion } from "@/components/page-motion";

export const metadata: Metadata = { title: "Platform" };

const PARTS = [
  { title: "Model registry with pinned weights", text: "Every model has a provider, a location (your hardware, a confidential provider or an external API), a licence and the sha256 of its weights. Swap the file and the model no longer matches its evidence." },
  { title: "Task evaluations with honest statistics", text: "Each model is scored on held-out examples of each task, with a Wilson 95% interval. Pass needs the lower bound above your bar on enough samples." },
  { title: "A gateway that enforces policy", text: "OpenAI-compatible. The data class decides where a request may run; passing evidence decides which model may serve the task. If nothing qualifies, the answer is 403." },
  { title: "Deployments that need evidence", text: "An alias such as orders points at a model only while that model has a passing, fresh evaluation for the task. Rollback checks the evidence again." },
  { title: "One tamper-evident ledger", text: "Evaluations, deployments, policy approvals, routing decisions and engine verdicts in one hash-chained file. Prompts and completions are never stored." },
  { title: "Your own computers, scheduled", text: "Fabric (ComputeMesh) schedules evaluation and fine-tuning jobs across workstations and servers you already own, instead of rented GPUs. Each job runs on one machine; their memory is not pooled." },
];

const LOCATIONS = [
  { loc: "owned", name: "Your hardware", text: "Workstations, servers or a rack you control. Restricted data may only run here." },
  { loc: "confidential", name: "Confidential provider", text: "A provider you have a contract with for confidential data, often in your region." },
  { loc: "external", name: "External API", text: "Any other API. Only public data, and only for tasks the model has passed." },
];

const RUNS = [
  {
    task: "Order extraction",
    metric: "JSON fields correct",
    bar: 0.8,
    rows: [{ model: "Qwen2.5-0.5B-Instruct, Q4_K_M, untuned", score: "0.980", ci: "0.950 to 0.992", verdict: "Pass" }],
    note: "4 errors in 200, mostly distractor numbers such as “that was 68 units”. Median latency 1.1 to 1.4 s for a single request on CPU.",
  },
  {
    task: "Ticket routing (8 queues)",
    metric: "exact match",
    bar: 0.85,
    rows: [
      { model: "Qwen2.5-0.5B-Instruct, untuned", score: "0.145", ci: "0.103 to 0.200", verdict: "Fail" },
      { model: "+ LoRA, 100 steps on 800 tickets (14 min on CPU)", score: "0.930", ci: "0.886 to 0.958", verdict: "Pass" },
      { model: "+ LoRA, 20 steps (second iteration)", score: "0.580", ci: "0.511 to 0.646", verdict: "Fail" },
    ],
    note: "The passing fine-tune got right 157 tickets the base model got wrong and lost none (exact McNemar p ≈ 5e-48).",
  },
];

const METHOD = [
  ["Data", "200 held-out items per task, generated synthetically; no customer data. Training and test sets are separate files with pinned digests."],
  ["Hardware", "One cloud VM with 4 vCPUs and no GPU, llama.cpp for inference. Run on 8 December 2026."],
  ["Statistics", "Per-item success rate with a Wilson 95% interval. A pass needs the lower bound at or above the bar with at least the minimum sample count."],
  ["Record", "Each number is a ledger record with the dataset digest, the weights hash, the provider location, n, the interval and every failure."],
];

const LIMITS = [
  "No frontier-model comparison yet. Cost per correct answer against a frontier API is the next run.",
  "The routing prompt lists queue codes but not the rules, which favours the fine-tune. A rules-in-prompt baseline belongs next to these numbers.",
  "Synthetic data is cleaner than real messages. Treat these as a demonstration of the method, not a forecast for your workflow.",
];

export default function Platform() {
  return (
    <>
      <PageIntro title="A control plane for AI you own." mark={[58, 42]}>
        <p>
          One binary and one ledger file. It decides which model serves each request, from evidence you can check, and it keeps a record a regulator or a customer can verify.
        </p>
      </PageIntro>

      <Section tinted title="What it adds to the engines">
        <dl className="grid gap-x-16 lg:grid-cols-2">
          {PARTS.map((p) => (
            <div key={p.title} className="relative py-8">
              <span data-anim="draw" aria-hidden="true" className="absolute inset-x-0 top-0 h-px bg-line-strong" />
              <dt data-anim="rise" className="text-2xl font-medium tracking-tight text-ink">{p.title}</dt>
              <dd data-anim="rise" data-delay="70" className="mt-3 max-w-[34rem] text-[16px] leading-relaxed text-muted">{p.text}</dd>
            </div>
          ))}
        </dl>
      </Section>

      <Section title="Three places a request can run." intro={<p>Your policy maps each class of data to the places it may go. The patterns here are the ones the product uses everywhere, including the logo.</p>}>
        <ul data-anim="stagger" className="grid gap-5 md:grid-cols-[1.5fr_1fr_1fr]">
          {LOCATIONS.map((l) => (
            <li key={l.loc}>
              <div data-cell={l.loc} className={`h-44 rounded-[14px] md:h-72 ${l.loc === "owned" ? "on-ink" : ""}`} aria-hidden="true" />
              <h3 className="mt-5 text-xl font-medium tracking-tight text-ink">{l.name}</h3>
              <p className="mt-2 max-w-[26rem] text-[16px] leading-relaxed text-muted">{l.text}</p>
            </li>
          ))}
        </ul>
      </Section>

      <Section tinted title="Existing clients keep working." intro={<p>Point any OpenAI-compatible client at the gateway. Two headers say what the data is and what the request is for; the response says where it ran.</p>}>
        <CodeBlock>{`curl $GATEWAY/v1/chat/completions \\
  -H "x-intelos-data-class: restricted" \\
  -d '{"model": "orders", "messages": [{"role": "user", "content": "..."}]}'

HTTP/1.1 200 OK
x-intelos-model: qwen-0.5b
x-intelos-location: owned`}</CodeBlock>
      </Section>

      <Section title="Evidence goes where your work already is." intro={<p>The same evidence that gates deployments can gate a pull request, and coding agents can read it through MCP.</p>}>
        <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
          <div>
            <h3 className="mb-3 font-semibold text-ink">In CI</h3>
            <CodeBlock>{`- run: codeproof verify . --diff origin/main
- run: intelos ingest codeproof .
- run: intelos gate -r codeproof   # exits 0, 1 or 3`}</CodeBlock>
          </div>
          <div>
            <h3 className="mb-3 font-semibold text-ink">For agents</h3>
            <CodeBlock>{`{ "mcpServers": { "intelligenceos": {
    "command": "intelos", "args": ["mcp", "-C", "/path/to/workspace"]
} } }`}</CodeBlock>
          </div>
        </div>
      </Section>

      <Section
        id="recorded-runs"
        title="Recorded runs, and how they were measured."
        intro={<p>Two small open models on business tasks, run end to end with the same commands a pilot uses. These are the measurements, with their limits.</p>}
      >
        <div className="space-y-10">
          {RUNS.map((r) => (
            <div key={r.task}>
              <h3 className="text-lg font-semibold text-ink">{r.task}</h3>
              <p className="mt-1 text-[15px] text-muted">
                Metric: {r.metric}, n = 200. Bar: lower bound ≥ {r.bar}.
              </p>
              <div className="mt-4 overflow-x-auto rounded-panel border border-line">
                <table className="w-full min-w-[820px] text-left text-[15px]">
                  <thead className="bg-sunken text-sm text-muted">
                    <tr>
                      <th scope="col" className="px-4 py-2.5 font-medium">Model</th>
                      <th scope="col" className="px-4 py-2.5 font-medium">Score</th>
                      <th scope="col" className="px-4 py-2.5 font-medium">95% interval</th>
                      <th scope="col" className="w-[30%] px-4 py-2.5 font-medium">Against the bar, 0 to 1</th>
                      <th scope="col" className="px-4 py-2.5 font-medium">Verdict</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-line bg-surface">
                    {r.rows.map((row) => (
                      <tr key={row.model}>
                        <td className="px-4 py-3 text-ink">{row.model}</td>
                        <td className="px-4 py-3 font-mono tabular-nums text-ink">
                          <span data-anim="count" data-to={row.score} data-decimals="3">
                            {row.score}
                          </span>
                        </td>
                        <td className="px-4 py-3 font-mono tabular-nums whitespace-nowrap text-ink-2">{row.ci}</td>
                        <td className="px-4 py-3">
                          <Interval verdict={row.verdict === "Pass" ? "pass" : "fail"} score={Number(row.score)} low={Number(row.ci.split(" to ")[0])} high={Number(row.ci.split(" to ")[1])} bar={r.bar} />
                        </td>
                        <td className={`px-4 py-3 font-medium ${row.verdict === "Pass" ? "text-pass" : "text-fail"}`}>
                          <span data-anim="scramble" data-delay="900">{row.verdict}</span>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <p className="mt-3 max-w-[46rem] text-[15px] text-muted">{r.note}</p>
            </div>
          ))}
        </div>
        <div className="mt-14 grid gap-12 lg:grid-cols-2">
          <dl data-anim="stagger" className="space-y-5">
            {METHOD.map(([k, v]) => (
              <div key={k} className="grid gap-1 sm:grid-cols-[7rem_minmax(0,1fr)] sm:gap-6">
                <dt className="font-medium text-ink">{k}</dt>
                <dd className="text-[15px] leading-relaxed text-muted">{v}</dd>
              </div>
            ))}
          </dl>
          <div>
            <h3 className="font-semibold text-ink">What these runs do not show</h3>
            <ul className="mt-3 space-y-3">
              {LIMITS.map((l) => (
                <li key={l} className="border-l-2 border-line-strong pl-4 text-[15px] leading-relaxed text-ink-2">
                  {l}
                </li>
              ))}
            </ul>
          </div>
        </div>
      </Section>
      <PageMotion />
    </>
  );
}
