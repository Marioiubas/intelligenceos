import type { Metadata } from "next";
import { CodeBlock, PageIntro, Section } from "@/components/page-intro";

export const metadata: Metadata = { title: "Platform" };

const PARTS = [
  { title: "Model registry with pinned weights", text: "Every model has a provider, a location (your hardware, a confidential provider or an external API), a licence and the sha256 of its weights. Swap the file and the model no longer matches its evidence." },
  { title: "Task evaluations with honest statistics", text: "Each model is scored on held-out examples of each task, with a Wilson 95% interval. Pass needs the lower bound above your bar on enough samples." },
  { title: "A gateway that enforces policy", text: "OpenAI-compatible. The data class decides where a request may run; passing evidence decides which model may serve the task. If nothing qualifies, the answer is 403." },
  { title: "Deployments that need evidence", text: "An alias such as orders points at a model only while that model has a passing, fresh evaluation for the task. Rollback checks the evidence again." },
  { title: "One tamper-evident ledger", text: "Evaluations, deployments, policy approvals, routing decisions and engine verdicts in one hash-chained file. Prompts and completions are never stored." },
  { title: "Your own computers as a cluster", text: "ComputeMesh pools workstations and servers you already own, so evaluation and fine-tuning run on them instead of rented GPUs." },
];

const LOCATIONS = [
  { loc: "owned", name: "Your hardware", text: "Workstations, servers or a rack you control. Restricted data may only run here." },
  { loc: "confidential", name: "Confidential provider", text: "A provider you have a contract with for confidential data, often in your region." },
  { loc: "external", name: "External API", text: "Any other API. Only public data, and only for tasks the model has passed." },
];

export default function Platform() {
  return (
    <>
      <PageIntro title="A control plane for AI you own.">
        <p>
          One binary and one ledger file. It decides which model serves each request, from evidence you can check, and it keeps a record a regulator or a customer can verify.
        </p>
      </PageIntro>

      <Section tinted title="What it adds to the engines">
        <dl className="grid gap-x-12 gap-y-10 md:grid-cols-2 lg:grid-cols-3">
          {PARTS.map((p) => (
            <div key={p.title}>
              <dt className="text-lg font-semibold text-ink">{p.title}</dt>
              <dd className="mt-2 text-[15px] leading-relaxed text-muted">{p.text}</dd>
            </div>
          ))}
        </dl>
      </Section>

      <Section title="Three places a request can run." intro={<p>Your policy maps each class of data to the places it may go. The patterns here are the ones the product uses everywhere, including the logo.</p>}>
        <ul className="grid gap-6 md:grid-cols-3">
          {LOCATIONS.map((l) => (
            <li key={l.loc} className="rounded-panel border border-line p-6">
              <span className={`loc-${l.loc} block size-10 rounded-[6px] text-ink`} aria-hidden />
              <h3 className="mt-5 text-lg font-semibold text-ink">{l.name}</h3>
              <p className="mt-2 text-[15px] leading-relaxed text-muted">{l.text}</p>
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
        <div className="grid gap-6 lg:grid-cols-2">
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
    </>
  );
}
