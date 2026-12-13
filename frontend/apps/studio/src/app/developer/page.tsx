"use client";
import { PageHeader } from "@/components/shell/page-header";
import { Code, Mono, Panel, TabPanel, Tabs } from "@/components/ui/primitives";
import { MaturityBadge, Unavailable } from "@/components/ui/status";

const CURL = `curl $INTELOS_GATEWAY/v1/chat/completions \\
  -H "Authorization: Bearer $INTELOS_GATEWAY_TOKEN" \\
  -H "x-intelos-data-class: restricted" \\
  -H "content-type: application/json" \\
  -d '{"model": "orders", "messages": [{"role": "user", "content": "40 units of AB-2231"}]}'`;

const PY = `from openai import OpenAI

client = OpenAI(base_url=f"{GATEWAY}/v1", api_key=GATEWAY_TOKEN)
r = client.chat.completions.with_raw_response.create(
    model="auto",
    messages=[{"role": "user", "content": "Printer on floor 3 is offline"}],
    extra_headers={"x-intelos-task": "ticket-routing", "x-intelos-data-class": "confidential"},
)
print(r.headers["x-intelos-model"], r.headers["x-intelos-location"])
print(r.parse().choices[0].message.content)`;

const TS = `import OpenAI from "openai";

const client = new OpenAI({ baseURL: \`\${GATEWAY}/v1\`, apiKey: GATEWAY_TOKEN });
const { data, response } = await client.chat.completions
  .create(
    { model: "orders", messages: [{ role: "user", content: "40 units of AB-2231" }] },
    { headers: { "x-intelos-data-class": "restricted" } },
  )
  .withResponse();
console.log(response.headers.get("x-intelos-location"), data.choices[0].message.content);`;

const ROUTE = `curl $INTELOS_GATEWAY/v1/route \\
  -H "x-intelos-data-class: restricted" -H "x-intelos-task: order-extraction" \\
  -d '{"model": "auto"}'`;

const MCP = `{
  "mcpServers": {
    "intelligenceos": { "command": "intelos", "args": ["mcp", "-C", "/path/to/workspace"] }
  }
}`;

const CI = `- run: codeproof verify . --diff origin/main
  continue-on-error: true   # the gate below decides
- run: intelos ingest codeproof .
- run: intelos gate -r codeproof
- run: intelos status --format markdown >> "$GITHUB_STEP_SUMMARY"
  if: always()`;

const HEADERS: [string, string, string][] = [
  ["x-intelos-data-class", "request", "public, confidential or restricted. Missing means the policy default."],
  ["x-intelos-task", "request", "Task name. Required with model \"auto\"; picks a model that passed this task."],
  ["x-intelos-model", "response", "The model that served the request."],
  ["x-intelos-location", "response", "owned, confidential or external."],
  ["x-intelos-data-class", "response", "The class the request was handled as."],
];

export default function Developer() {
  return (
    <>
      <PageHeader
        engine="intelos"
        title="Developer"
        description="The gateway speaks the OpenAI chat completions API, so existing clients work by changing the base URL. Two headers tell it what the data is and what the request is for."
        capabilities={["playground", "developer"]}
      />
      <div className="grid gap-5 xl:grid-cols-[minmax(0,1fr)_380px]">
        <div className="space-y-5">
          <Panel title="Send a request" actions={<MaturityBadge maturity="live" />}>
            <Tabs items={[{ value: "curl", label: "curl" }, { value: "py", label: "Python" }, { value: "ts", label: "TypeScript" }, { value: "route", label: "Explain a route" }]}>
              <TabPanel value="curl"><Code>{CURL}</Code></TabPanel>
              <TabPanel value="py"><Code>{PY}</Code></TabPanel>
              <TabPanel value="ts"><Code>{TS}</Code></TabPanel>
              <TabPanel value="route">
                <Code>{ROUTE}</Code>
                <p className="mt-2 text-sm text-muted">Returns the routing decision and every candidate with its reason, without sending anything to a model.</p>
              </TabPanel>
            </Tabs>
            <p className="mt-4 text-sm text-muted">
              <Mono className="text-xs">model</Mono> is a deployment alias, a registered model name, or <Mono className="text-xs">auto</Mono>. A request that no allowed, evaluated model can serve gets <Mono className="text-xs">403 policy_denied</Mono> with the reasons. Prompts and completions are never written to the ledger.
            </p>
          </Panel>
          <Panel title="Headers" flush>
            <table className="w-full text-sm">
              <tbody>
                {HEADERS.map(([h, dir, what]) => (
                  <tr key={h + dir} className="border-t border-line first:border-t-0">
                    <td className="px-4 py-2.5 align-top"><Mono className="text-xs text-ink">{h}</Mono></td>
                    <td className="px-4 py-2.5 align-top text-xs text-muted">{dir}</td>
                    <td className="px-4 py-2.5 text-ink-2">{what}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </Panel>
          <div className="grid gap-5 lg:grid-cols-2">
            <Panel title="Coding agents (MCP)" actions={<MaturityBadge maturity="live" />}>
              <Code>{MCP}</Code>
              <p className="mt-2 text-sm text-muted">Read-only by default: posture, gate, ledger queries and verification. Ingest and record tools need <Mono className="text-xs">--allow-write</Mono>.</p>
            </Panel>
            <Panel title="CI gate" actions={<MaturityBadge maturity="live" />}>
              <Code>{CI}</Code>
            </Panel>
          </div>
        </div>
        <div className="space-y-5">
          <Panel title="API keys" actions={<MaturityBadge maturity="design-only" />}>
            <Unavailable title="One shared token today" note="The gateway accepts a single bearer token from the environment variable named in [gateway] token_env. Scoped, per-application keys with their own data classes and budgets are designed but not implemented, so no keys are listed or created here." />
          </Panel>
          <Panel title="SDK" actions={<MaturityBadge maturity="design-only" />}>
            <p className="text-sm text-muted">There is no Intelligence OS SDK. Use any OpenAI-compatible client, as above; the extra headers are the whole interface.</p>
          </Panel>
        </div>
      </div>
    </>
  );
}
