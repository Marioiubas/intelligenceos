"use client";
/**
 * Register a model. Studio (IntelligenceOS) has no write API by design: a model
 * becomes routable only when it is in intelos.toml and the policy is
 * re-approved with a signature. So this flow validates the input with Zod and
 * produces the exact TOML and commands for an operator to apply. It never
 * claims the model was registered.
 */
import { Check, Copy, X } from "lucide-react";
import { Dialog } from "radix-ui";
import { useMemo, useState } from "react";
import { z } from "zod";
import { cn } from "@/lib/cn";
import { PROVIDERS, TASKS } from "@/lib/services/mock/data";
import { Button, Code, Input, Label, Select } from "../ui/primitives";
import { Caveat, LocationGlyph, MaturityBadge } from "../ui/status";

const Form = z.object({
  name: z.string().regex(/^[a-z0-9][a-z0-9._-]{1,62}$/, "Lowercase letters, digits, dot, dash or underscore; 2–63 characters"),
  provider: z.string().min(1),
  upstream: z.string().min(1, "The model name the provider expects"),
  weights: z.string().optional(),
  sha256: z.string().regex(/^[0-9a-f]{64}$/, "64 lowercase hex characters").optional().or(z.literal("")),
  license: z.string().optional(),
  task: z.string().optional(),
});

export function RegisterModelDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  const [f, setF] = useState({ name: "", provider: "rack-gpu", upstream: "", weights: "", sha256: "", license: "", task: "order-extraction" });
  const [copied, setCopied] = useState<string | null>(null);
  const parsed = Form.safeParse(f);
  const errors = parsed.success ? {} : Object.fromEntries(parsed.error.issues.map((i) => [i.path[0], i.message]));
  const provider = PROVIDERS.find((p) => p.name === f.provider)!;
  const touched = (k: keyof typeof f) => f[k] !== "";

  const toml = useMemo(() => {
    const lines = ["[[models]]", `name = "${f.name || "my-model"}"`, `provider = "${f.provider}"`, `upstream = "${f.upstream || "model-id"}"`];
    if (f.weights) lines.push(`weights = "${f.weights}"`);
    if (f.sha256) lines.push(`sha256 = "${f.sha256}"`);
    if (f.license) lines.push(`license = "${f.license}"`);
    return lines.join("\n");
  }, [f]);
  const commands = [
    `# 1. Add the block above to intelos.toml, then sign the new policy`,
    `intelos policy approve --key ~/.intelos/approver.key --by "<your name>" --note "register ${f.name || "my-model"}"`,
    f.task ? `# 2. Produce evidence for the task it should serve\nintelos eval --task ${f.task} --model ${f.name || "my-model"}` : "",
    f.task ? `# 3. Deploy only once the evaluation passes\nintelos deploy <alias> --model ${f.name || "my-model"} --task ${f.task}` : "",
  ]
    .filter(Boolean)
    .join("\n");

  const copy = (k: string, text: string) => {
    navigator.clipboard?.writeText(text);
    setCopied(k);
    setTimeout(() => setCopied(null), 1400);
  };

  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-ink/25" />
        <Dialog.Content className="fixed top-1/2 left-1/2 z-50 flex max-h-[90dvh] w-[min(920px,calc(100vw-24px))] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-panel border border-line bg-surface shadow-float" aria-describedby="register-desc">
          <header className="flex items-start justify-between border-b border-line px-5 py-4">
            <div>
              <Dialog.Title className="text-md font-semibold">Register a model</Dialog.Title>
              <p id="register-desc" className="mt-0.5 text-sm text-muted">
                Produces the registry entry and the signed-policy commands. Nothing changes until an operator applies them.
              </p>
            </div>
            <div className="flex items-center gap-2">
              <MaturityBadge maturity="bridge" />
              <Dialog.Close className="rounded-control p-1.5 text-muted hover:bg-sunken hover:text-ink" aria-label="Close">
                <X size={16} />
              </Dialog.Close>
            </div>
          </header>
          <div className="scrollbar-thin grid flex-1 gap-0 overflow-y-auto md:grid-cols-2">
            <form className="space-y-4 border-b border-line p-5 md:border-r md:border-b-0" onSubmit={(e) => e.preventDefault()}>
              <div>
                <Label htmlFor="m-name">Name</Label>
                <Input id="m-name" placeholder="llama-3.1-8b-q8" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} aria-invalid={touched("name") && !!errors.name} />
                {touched("name") && errors.name && <p className="mt-1 text-xs text-fail">{errors.name}</p>}
              </div>
              <div>
                <Label htmlFor="m-provider" hint="where it runs">
                  Provider
                </Label>
                <Select id="m-provider" value={f.provider} onChange={(e) => setF({ ...f, provider: e.target.value })}>
                  {PROVIDERS.map((p) => (
                    <option key={p.name} value={p.name}>
                      {p.name} ({p.location}, {p.runtime})
                    </option>
                  ))}
                </Select>
                <p className="mt-1.5 flex items-center gap-1.5 text-xs text-muted">
                  <LocationGlyph location={provider.location} />
                  {provider.location === "owned" && "Your hardware. Allowed for every data class."}
                  {provider.location === "confidential" && "Confidential cloud. Allowed for public and confidential data."}
                  {provider.location === "external" && "Third-party API. Allowed for public data only."}
                </p>
              </div>
              <div>
                <Label htmlFor="m-upstream" hint="the id the provider expects">
                  Upstream model
                </Label>
                <Input id="m-upstream" placeholder="meta-llama/Llama-3.1-8B-Instruct" value={f.upstream} onChange={(e) => setF({ ...f, upstream: e.target.value })} />
              </div>
              {provider.location === "owned" && (
                <>
                  <div>
                    <Label htmlFor="m-weights" hint="optional">
                      Weights file
                    </Label>
                    <Input id="m-weights" placeholder="models/llama-3.1-8b-q8_0.gguf" value={f.weights} onChange={(e) => setF({ ...f, weights: e.target.value })} />
                  </div>
                  <div>
                    <Label htmlFor="m-sha" hint="pins the exact weights">
                      sha256
                    </Label>
                    <Input id="m-sha" className="font-mono text-xs" placeholder="shasum -a 256 the weights file" value={f.sha256} onChange={(e) => setF({ ...f, sha256: e.target.value.trim().toLowerCase() })} />
                    {touched("sha256") && errors.sha256 && <p className="mt-1 text-xs text-fail">{errors.sha256}</p>}
                  </div>
                </>
              )}
              <div className="grid grid-cols-2 gap-3">
                <div>
                  <Label htmlFor="m-license">Licence</Label>
                  <Input id="m-license" placeholder="apache-2.0" value={f.license} onChange={(e) => setF({ ...f, license: e.target.value })} />
                </div>
                <div>
                  <Label htmlFor="m-task">First task</Label>
                  <Select id="m-task" value={f.task} onChange={(e) => setF({ ...f, task: e.target.value })}>
                    <option value="">None yet</option>
                    {TASKS.map((t) => (
                      <option key={t.name}>{t.name}</option>
                    ))}
                  </Select>
                </div>
              </div>
            </form>
            <div className="space-y-4 p-5">
              <div>
                <div className="mb-1.5 flex items-center justify-between">
                  <span className="text-xs font-medium text-ink-2">intelos.toml</span>
                  <Button size="sm" variant="ghost" onClick={() => copy("toml", toml)} disabled={!parsed.success}>
                    {copied === "toml" ? <Check size={13} /> : <Copy size={13} />} Copy
                  </Button>
                </div>
                <Code className={cn(!parsed.success && "opacity-60")}>{toml}</Code>
              </div>
              <div>
                <div className="mb-1.5 flex items-center justify-between">
                  <span className="text-xs font-medium text-ink-2">Then run</span>
                  <Button size="sm" variant="ghost" onClick={() => copy("cmd", commands)} disabled={!parsed.success}>
                    {copied === "cmd" ? <Check size={13} /> : <Copy size={13} />} Copy
                  </Button>
                </div>
                <Code>{commands}</Code>
              </div>
              <Caveat>
                The model cannot serve traffic until the policy is re-approved and an evaluation passes. Changing the registry without approval makes the gateway refuse every request, by design.
              </Caveat>
            </div>
          </div>
          <footer className="flex justify-end gap-2 border-t border-line px-5 py-3">
            <Dialog.Close asChild>
              <Button variant="ghost">Close</Button>
            </Dialog.Close>
            <Button variant="primary" disabled={!parsed.success} onClick={() => copy("all", `${toml}\n\n${commands}`)}>
              {copied === "all" ? "Copied" : "Copy entry and commands"}
            </Button>
          </footer>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
