"use client";
import { useMutation } from "@tanstack/react-query";
import { ArrowUp, Ban, RotateCcw } from "lucide-react";
import { useRef, useState } from "react";
import { EvidenceChip } from "@/components/evidence/evidence-inspector";
import { PageHeader } from "@/components/shell/page-header";
import { Button, Code, Label, Mono, Panel, Select, Textarea } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { Caveat, LocationGlyph, LocationTag, SourceStamp, Unavailable, VerdictGlyph } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { useDataSource } from "@/lib/data-source";
import { useStudio } from "@/lib/hooks/use-studio";
import type { ChatResult } from "@/lib/services/contract";
import type { Location } from "@/lib/services/schemas";

const EXAMPLES: Record<string, string> = {
  "order-extraction": "Hi, please send 40 units of AB-2231 to the Rotterdam depot by Friday.",
  "ticket-routing": "I was charged twice for order 88213, €480 each. I need the money back.",
  "": "Summarise our returns policy in two sentences.",
};

type Turn = { role: "user" | "assistant"; content: string; meta?: ChatResult; refused?: boolean };

export default function Playground() {
  const { api, source } = useDataSource();
  const [target, setTarget] = useState("auto");
  const [task, setTask] = useState("order-extraction");
  const [dataClass, setDataClass] = useState("confidential");
  const [system, setSystem] = useState("");
  const [input, setInput] = useState(EXAMPLES["order-extraction"]);
  const [turns, setTurns] = useState<Turn[]>([]);
  const listRef = useRef<HTMLDivElement>(null);

  const models = useStudio("models");
  const deployments = useStudio("deployments");
  const route = useStudio("route", { task: task || undefined, data_class: dataClass, model: target === "auto" ? undefined : target });

  const send = useMutation({
    mutationFn: async (content: string) => {
      const messages = [...(system ? [{ role: "system" as const, content: system }] : []), ...turns.map((t) => ({ role: t.role, content: t.content })), { role: "user" as const, content }];
      return api.chat({ messages, task: task || undefined, data_class: dataClass, model: target === "auto" ? undefined : target });
    },
    onMutate: (content) => setTurns((t) => [...t, { role: "user", content }]),
    onSuccess: (r) => {
      const d = r.data;
      if (!d) return;
      setTurns((t) => [...t, { role: "assistant", content: d.ok ? (d.content ?? "") : (d.refusal?.message ?? "Refused"), meta: d, refused: !d.ok }]);
      requestAnimationFrame(() => listRef.current?.scrollTo({ top: listRef.current.scrollHeight, behavior: "smooth" }));
    },
  });

  const submit = () => {
    if (!input.trim() || send.isPending) return;
    send.mutate(input.trim());
    setInput("");
  };

  const aliases = Object.keys(deployments.data?.data?.current ?? {});

  return (
    <>
      <PageHeader
        title="Playground"
        description="Send a request through the policy gateway exactly as your application would. The gateway picks the cheapest model with passing evidence that the data class allows, or refuses. It never falls back to an unapproved model."
        capabilities={["playground", "route"]}
      />

      <div className="grid gap-5 xl:grid-cols-[minmax(0,1fr)_400px]">
        <Panel
          title="Conversation"
          actions={
            <>
              <SourceStamp source={send.data?.source ?? (source === "demo" ? "demo" : undefined)} />
              <Button size="sm" variant="ghost" onClick={() => setTurns([])} disabled={!turns.length}>
                <RotateCcw size={13} /> Clear
              </Button>
            </>
          }
          flush
          bodyClassName="flex min-h-[520px] flex-col"
        >
          <div className="border-b border-line px-4 py-3">
            <Label htmlFor="sys" hint="optional">
              System prompt
            </Label>
            <Textarea id="sys" rows={1} className="min-h-9" placeholder="Leave empty to use the task's own system prompt" value={system} onChange={(e) => setSystem(e.target.value)} />
          </div>
          <div ref={listRef} className="scrollbar-thin flex-1 space-y-4 overflow-y-auto px-4 py-4" aria-live="polite">
            {turns.length === 0 && <p className="text-sm text-muted">Pick a task and a data class on the right, then send. Try the restricted class with the external model to see a refusal.</p>}
            {turns.map((t, i) => (
              <div key={i} className={cn("max-w-[85%]", t.role === "user" ? "ml-auto" : "")}>
                <div className={cn("rounded-panel px-3.5 py-2.5 text-sm leading-relaxed whitespace-pre-wrap", t.role === "user" ? "bg-ink text-paper" : t.refused ? "border border-fail/40 bg-fail-wash text-ink" : "border border-line bg-paper text-ink")}>
                  {t.refused && (
                    <span className="mb-1 flex items-center gap-1.5 text-xs font-medium text-fail">
                      <Ban size={13} /> 403 policy_denied
                    </span>
                  )}
                  {t.meta?.ok && t.content.startsWith("{") ? <Mono>{t.content}</Mono> : t.content}
                </div>
                {t.meta?.ok && (
                  <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-2xs text-muted">
                    <span className="inline-flex items-center gap-1">
                      {t.meta.location && <LocationGlyph location={t.meta.location as Location} size={8} />}
                      {t.meta.model}
                    </span>
                    <span>{t.meta.latency_ms} ms</span>
                    {t.meta.usage && (
                      <span>
                        {t.meta.usage.prompt_tokens} + {t.meta.usage.completion_tokens} tokens
                      </span>
                    )}
                    <span>class {t.meta.data_class}</span>
                  </div>
                )}
              </div>
            ))}
            {send.isPending && <div className="h-9 w-40 animate-pulse rounded-panel bg-sunken" aria-label="Waiting for the gateway" />}
            {send.data?.source === "unavailable" && <Unavailable note={send.data.note} />}
            {send.error && <Unavailable title="The gateway returned an error" note={String((send.error as Error).message)} />}
          </div>
          <form
            className="flex items-end gap-2 border-t border-line p-3"
            onSubmit={(e) => {
              e.preventDefault();
              submit();
            }}
          >
            <Textarea
              aria-label="Message"
              rows={2}
              className="min-h-11 flex-1 resize-none"
              value={input}
              onChange={(e) => setInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  submit();
                }
              }}
            />
            <Button variant="primary" type="submit" disabled={!input.trim() || send.isPending} aria-label="Send">
              <ArrowUp size={15} />
            </Button>
          </form>
        </Panel>

        <div className="space-y-5">
          <Panel title="Request">
            <div className="space-y-3">
              <div>
                <Label htmlFor="target">Model or alias</Label>
                <Select id="target" value={target} onChange={(e) => setTarget(e.target.value)}>
                  <option value="auto">auto (let policy choose)</option>
                  {aliases.length > 0 && (
                    <optgroup label="Deployments">
                      {aliases.map((a) => (
                        <option key={a} value={a}>
                          {a}
                        </option>
                      ))}
                    </optgroup>
                  )}
                  <optgroup label="Models">
                    {(models.data?.data ?? []).map((m) => (
                      <option key={m.name} value={m.name}>
                        {m.name}
                      </option>
                    ))}
                  </optgroup>
                </Select>
              </div>
              <div className="grid grid-cols-2 gap-3">
                <div>
                  <Label htmlFor="task">Task</Label>
                  <Select
                    id="task"
                    value={task}
                    onChange={(e) => {
                      setTask(e.target.value);
                      setInput(EXAMPLES[e.target.value] ?? "");
                    }}
                  >
                    <option value="order-extraction">order-extraction</option>
                    <option value="ticket-routing">ticket-routing</option>
                    <option value="">none</option>
                  </Select>
                </div>
                <div>
                  <Label htmlFor="dc">Data class</Label>
                  <Select id="dc" value={dataClass} onChange={(e) => setDataClass(e.target.value)}>
                    <option value="public">public</option>
                    <option value="confidential">confidential</option>
                    <option value="restricted">restricted</option>
                  </Select>
                </div>
              </div>
            </div>
          </Panel>

          <Panel title="Routing decision" description="What the gateway will do with this request, before you send it." actions={<SourceStamp source={route.data?.source} note={route.data?.note} />}>
            <QueryView query={route}>
              {(d) => (
                <div>
                  {d.selected ? (
                    <p className="text-sm text-ink">
                      Routes to <Mono className="font-medium">{d.selected}</Mono>
                      {d.deployment && (
                        <>
                          {" "}
                          via alias <Mono>{d.deployment.alias}</Mono>
                        </>
                      )}
                      .
                    </p>
                  ) : (
                    <Caveat tone="gate">
                      <span className="font-medium">Refused.</span> {d.refusal}
                    </Caveat>
                  )}
                  <p className="mt-2 text-xs text-muted">
                    Class <Mono>{d.data_class}</Mono> may run on: {d.allowed_locations.join(", ")}.
                  </p>
                  <ul className="mt-3 divide-y divide-line rounded-control border border-line">
                    {d.candidates.map((c) => (
                      <li key={c.model} className={cn("px-3 py-2", c.model === d.selected && "bg-pass-wash/60")}>
                        <div className="flex items-center gap-2">
                          <VerdictGlyph verdict={c.eligible ? "pass" : "fail"} className={c.eligible ? "text-pass" : "text-fail"} />
                          <Mono className="text-xs text-ink">{c.model}</Mono>
                          <LocationTag location={c.location} className="ml-auto" />
                        </div>
                        {c.reasons.length > 0 && (
                          <ul className="mt-1 ml-5 space-y-0.5 text-xs text-muted">
                            {c.reasons.map((r) => (
                              <li key={r}>{r}</li>
                            ))}
                          </ul>
                        )}
                        {c.evaluation && (
                          <div className="mt-1 ml-5 flex items-center gap-2 text-xs text-muted">
                            <EvidenceChip seq={c.evaluation.seq} verdict={c.evaluation.status} />
                            {c.evaluation.score != null && <span className="tabular-nums">score {c.evaluation.score.toFixed(3)}</span>}
                            {c.evaluation.usd_per_request != null && <span className="tabular-nums">${c.evaluation.usd_per_request.toFixed(4)}/req</span>}
                          </div>
                        )}
                      </li>
                    ))}
                  </ul>
                </div>
              )}
            </QueryView>
          </Panel>

          <Panel title="Same request from your code">
            <Code className="text-2xs">{`curl $INTELOS_GATEWAY/v1/chat/completions \\
  -H "x-intelos-data-class: ${dataClass}"${task ? ` \\\n  -H "x-intelos-task: ${task}"` : ""} \\
  -d '{"model": "${target}", "messages": [...]}'`}</Code>
          </Panel>
        </div>
      </div>
    </>
  );
}
