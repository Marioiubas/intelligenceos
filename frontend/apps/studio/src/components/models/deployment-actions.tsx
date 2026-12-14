"use client";
/**
 * Deploy and roll back, in live mode, through the control API only.
 *
 * The Studio never decides whether a deployment is allowed: `intelos api`
 * runs the same evidence and policy checks as `intelos deploy` and either
 * records the write in the ledger or refuses it. A refusal is shown verbatim.
 * When writes are not available (CLI bridge, writes disabled, no token) the
 * form produces the command for an operator instead and says why.
 */
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Check, Copy, RotateCcw, Rocket, ShieldX, X } from "lucide-react";
import Link from "next/link";
import { Dialog } from "radix-ui";
import { useId, useMemo, useState } from "react";
import { EvidenceChip } from "@/components/evidence/evidence-inspector";
import { useDataSource } from "@/lib/data-source";
import { useStudio } from "@/lib/hooks/use-studio";
import type { DeployRequest, WriteResult } from "@/lib/services/contract";
import type { Deployment, ModelEntry } from "@/lib/services/schemas";
import { Button, Code, Input, Label, Mono, Select } from "../ui/primitives";
import { Caveat } from "../ui/status";

type Pending = { kind: "deploy"; req: DeployRequest } | { kind: "rollback"; alias: string; from: string };

const NAME = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/;

export function deployCommand(r: Partial<DeployRequest>) {
  return `intelos deploy ${r.alias || "<alias>"} --model ${r.model || "<model>"}${r.task ? ` --task ${r.task}` : ""}`;
}

/** The live write state: whether this Studio can write, and why (from GET /api/v1/health via the Studio server). */
export function useWrites() {
  const backend = useStudio("backend");
  const b = backend.data?.data ?? null;
  return { backend: b, loading: backend.isLoading, enabled: Boolean(b?.writesEnabled && b.kind === "api"), reason: b?.writesReason ?? backend.data?.note ?? null };
}

export function DeploymentActions({ models, current }: { models: ModelEntry[]; current: Record<string, Deployment> }) {
  const { source, api } = useDataSource();
  const qc = useQueryClient();
  const writes = useWrites();
  const aliases = Object.keys(current);
  const [form, setForm] = useState<DeployRequest>({ alias: aliases[0] ?? "", model: "", task: "" });
  const [pending, setPending] = useState<Pending | null>(null);
  const [copied, setCopied] = useState(false);
  const listId = useId();

  const model = models.find((m) => m.name === form.model);
  const tasks = useMemo(() => model?.evaluations.map((e) => e.task) ?? [], [model]);
  const valid = NAME.test(form.alias) && Boolean(form.model) && (!form.task || NAME.test(form.task));

  const mutation = useMutation<WriteResult, Error, Pending>({
    mutationKey: [source, "deployment-write"],
    mutationFn: (p) => (p.kind === "deploy" ? api.deploy(p.req) : api.rollback(p.alias)),
    onSettled: () => {
      // Refresh whatever the write may have changed, whatever the outcome.
      for (const key of ["deployments", "ledger", "posture", "backend", "route"]) qc.invalidateQueries({ queryKey: [source, key] });
    },
  });

  const confirm = () => {
    if (!pending) return;
    mutation.mutate(pending);
    setPending(null);
  };

  const cmd = deployCommand(form);
  const copy = () => {
    navigator.clipboard?.writeText(cmd);
    setCopied(true);
    setTimeout(() => setCopied(false), 1400);
  };

  return (
    <div className="space-y-3 border-t border-line px-4 py-4">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <h3 className="text-sm font-semibold text-ink">{writes.enabled ? "Change a deployment" : "Deploy from the command line"}</h3>
        {writes.backend?.kind === "api" && writes.enabled && (
          <span className="text-xs text-muted">
            Writes go to <Mono>intelos api</Mono> at <Mono>{writes.backend.apiHost}</Mono>
          </span>
        )}
      </div>

      <form
        className="grid gap-3 sm:grid-cols-[minmax(0,1fr)_minmax(0,1.3fr)_minmax(0,1.3fr)_auto] sm:items-end"
        onSubmit={(e) => {
          e.preventDefault();
          if (valid && writes.enabled) setPending({ kind: "deploy", req: { alias: form.alias, model: form.model, task: form.task || undefined } });
        }}
      >
        <div>
          <Label htmlFor="dep-alias">Alias</Label>
          <Input id="dep-alias" list={listId} value={form.alias} onChange={(e) => setForm({ ...form, alias: e.target.value.trim() })} placeholder="orders" aria-invalid={form.alias !== "" && !NAME.test(form.alias)} />
          <datalist id={listId}>
            {aliases.map((a) => (
              <option key={a} value={a} />
            ))}
          </datalist>
        </div>
        <div>
          <Label htmlFor="dep-model">Model</Label>
          <Select id="dep-model" value={form.model} onChange={(e) => setForm({ ...form, model: e.target.value, task: models.find((m) => m.name === e.target.value)?.evaluations[0]?.task ?? "" })}>
            <option value="">Choose a model</option>
            {models.map((m) => (
              <option key={m.name} value={m.name}>
                {m.name}
              </option>
            ))}
          </Select>
        </div>
        <div>
          <Label htmlFor="dep-task" hint="the evaluation that gates it">
            Task
          </Label>
          <Select id="dep-task" value={form.task ?? ""} onChange={(e) => setForm({ ...form, task: e.target.value })}>
            <option value="">None (only if the policy requires no evaluation)</option>
            {tasks.map((t) => (
              <option key={t} value={t}>
                {t}
              </option>
            ))}
          </Select>
        </div>
        {writes.enabled ? (
          <Button type="submit" variant="primary" disabled={!valid || mutation.isPending}>
            <Rocket size={14} /> {mutation.isPending ? "Sending…" : "Deploy…"}
          </Button>
        ) : (
          <Button type="button" variant="secondary" onClick={copy} disabled={!valid}>
            {copied ? <Check size={14} /> : <Copy size={14} />} Copy command
          </Button>
        )}
      </form>

      {!writes.enabled && (
        <>
          <Code>{cmd}</Code>
          <p className="text-xs text-muted" data-testid="writes-reason">
            {writes.loading ? "Checking whether this Studio can write…" : writes.reason}
          </p>
        </>
      )}

      {aliases.length > 0 && writes.enabled && (
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-xs text-muted">Roll back to the model each alias served before:</span>
          {aliases.map((a) => (
            <Button key={a} size="sm" variant="secondary" disabled={mutation.isPending} onClick={() => setPending({ kind: "rollback", alias: a, from: current[a].model })}>
              <RotateCcw size={12} /> Roll back {a}
            </Button>
          ))}
        </div>
      )}
      {aliases.length > 0 && !writes.enabled && (
        <p className="text-xs text-muted">
          Roll back with <Mono className="text-ink-2">intelos rollback &lt;alias&gt;</Mono>.
        </p>
      )}

      <div aria-live="polite">
        {mutation.isError && (
          <Caveat tone="warn">
            <span className="font-medium">The write did not complete.</span> {mutation.error.message}
          </Caveat>
        )}
        {mutation.data && <WriteOutcomeView result={mutation.data} />}
      </div>

      <ConfirmDialog pending={pending} onCancel={() => setPending(null)} onConfirm={confirm} />
    </div>
  );
}

function WriteOutcomeView({ result }: { result: WriteResult }) {
  if (result.outcome === "recorded")
    return (
      <Caveat>
        <span className="font-medium">Recorded.</span> {result.title}. Ledger record <EvidenceChip seq={result.seq} />
        {result.evaluation_seq != null && (
          <>
            {" "}
            gated by evaluation <EvidenceChip seq={result.evaluation_seq} />
          </>
        )}
        .{" "}
        <Link href="/ledger?kind=deployment" className="underline underline-offset-2 hover:text-ink">
          Open the ledger
        </Link>
      </Caveat>
    );
  if (result.outcome === "unchanged")
    return (
      <Caveat>
        <span className="font-medium">Nothing changed.</span> {result.message}
      </Caveat>
    );
  if (result.outcome === "refused")
    return (
      <div role="alert" className="flex gap-2.5 rounded-control border border-fail/30 bg-fail-wash px-3 py-2.5 text-sm text-ink">
        <ShieldX size={15} className="mt-0.5 shrink-0 text-fail" aria-hidden />
        <div className="min-w-0 leading-snug">
          <div className="font-medium text-fail">Refused by policy/evidence</div>
          <p className="mt-1 font-mono text-xs break-words whitespace-pre-wrap text-ink-2" data-testid="refusal-message">
            {result.message}
          </p>
          <p className="mt-1 text-xs text-muted">Nothing was recorded in the ledger.</p>
        </div>
      </div>
    );
  return (
    <Caveat tone="warn">
      <span className="font-medium">Not sent.</span> {result.message}
    </Caveat>
  );
}

function ConfirmDialog({ pending, onCancel, onConfirm }: { pending: Pending | null; onCancel: () => void; onConfirm: () => void }) {
  const title = !pending ? "" : pending.kind === "deploy" ? `Deploy ${pending.req.alias} → ${pending.req.model}?` : `Roll back ${pending.alias}?`;
  return (
    <Dialog.Root open={pending != null} onOpenChange={(o) => !o && onCancel()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-ink/25" />
        <Dialog.Content className="fixed top-1/2 left-1/2 z-50 w-[min(520px,calc(100vw-24px))] -translate-x-1/2 -translate-y-1/2 rounded-panel border border-line bg-surface shadow-float" aria-describedby="deploy-confirm-desc">
          <header className="flex items-start justify-between border-b border-line px-5 py-4">
            <Dialog.Title className="text-md font-semibold">{title}</Dialog.Title>
            <Dialog.Close className="rounded-control p-1.5 text-muted hover:bg-sunken hover:text-ink" aria-label="Close">
              <X size={16} />
            </Dialog.Close>
          </header>
          {pending && (
            <div id="deploy-confirm-desc" className="space-y-3 px-5 py-4 text-sm text-ink-2">
              {pending.kind === "deploy" ? (
                <p>
                  Alias <Mono className="text-ink">{pending.req.alias}</Mono> will serve <Mono className="text-ink">{pending.req.model}</Mono>
                  {pending.req.task ? (
                    <>
                      {" "}
                      for <Mono className="text-ink">{pending.req.task}</Mono>
                    </>
                  ) : (
                    " with no task"
                  )}
                  , if the server accepts it.
                </p>
              ) : (
                <p>
                  Alias <Mono className="text-ink">{pending.alias}</Mono> currently serves <Mono className="text-ink">{pending.from}</Mono>. It will go back to the model it served before, if the server accepts it.
                </p>
              )}
              <p className="text-xs text-muted">
                The control API checks the approved policy and the evaluation evidence, exactly as <Mono>intelos {pending.kind === "deploy" ? "deploy" : "rollback"}</Mono> does. If it refuses, nothing is recorded and you will see its reason. If it accepts, the change takes effect for new gateway requests and is appended to the ledger.
              </p>
            </div>
          )}
          <footer className="flex justify-end gap-2 border-t border-line px-5 py-3">
            <Button variant="ghost" onClick={onCancel}>
              Cancel
            </Button>
            <Button variant="primary" onClick={onConfirm}>
              {pending?.kind === "rollback" ? `Roll back ${pending.alias}` : pending ? `Deploy ${pending.req.alias}` : "Confirm"}
            </Button>
          </footer>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
