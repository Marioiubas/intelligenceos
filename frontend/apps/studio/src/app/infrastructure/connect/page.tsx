"use client";
import { ArrowLeft, Check, Copy } from "lucide-react";
import Link from "next/link";
import { useState } from "react";
import { PageHeader } from "@/components/shell/page-header";
import { Button, Code, Input, Label, Panel, Select } from "@/components/ui/primitives";
import { Caveat } from "@/components/ui/status";

/**
 * Generates the exact commands to join a computer to the mesh. The Studio
 * never sees the worker token: it is created on the coordinator and pasted on
 * the new machine.
 */
export default function Connect() {
  const [f, setF] = useState({ coordinator: "10.0.4.2:7878", fingerprint: "sha256:d3a661fa…", name: "", os: "linux", slots: "", memory: "", tags: "", gpus: "" });
  const [copied, setCopied] = useState<string | null>(null);
  const name = f.name || "<machine>";
  const install = f.os === "windows" ? "# Download cmesh.exe from your coordinator's release page" : "cargo install --git <your computemesh repository> cmesh   # or copy the release binary";
  const worker = [
    `cmesh worker -c ${f.coordinator} -f ${f.fingerprint} -t <token printed above>`,
    f.slots && `--slots ${f.slots}`,
    f.memory && `--memory ${f.memory}`,
    ...f.tags.split(/[\s,]+/).filter(Boolean).map((t) => `--tag ${t}`),
    f.gpus && `--gpu-ids ${f.gpus}`,
  ]
    .filter(Boolean)
    .join(" \\\n  ");
  const steps = [
    { title: "On the coordinator, create a token for this machine", code: `cmesh token create --name ${name} --expires 90d` },
    { title: "On the new machine, install cmesh", code: install },
    { title: "Start the worker", code: worker },
  ];
  const copy = (i: number, text: string) => {
    navigator.clipboard?.writeText(text);
    setCopied(String(i));
    setTimeout(() => setCopied(null), 1400);
  };

  return (
    <>
      <Link href="/infrastructure" className="mb-3 inline-flex items-center gap-1 text-xs text-muted hover:text-ink">
        <ArrowLeft size={12} /> Infrastructure
      </Link>
      <PageHeader engine="computemesh" title="Connect a computer" description="Any machine on your network can join: a workstation under a desk, a rack server, a Mac. It offers its free cores, memory and GPUs, and leaves when you stop the worker." capabilities={["mesh-connect"]} />
      <div className="grid gap-5 lg:grid-cols-[360px_minmax(0,1fr)]">
        <Panel title="This machine">
          <form className="space-y-3" onSubmit={(e) => e.preventDefault()}>
            <div>
              <Label htmlFor="c-name">Name</Label>
              <Input id="c-name" placeholder="tower-2" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
            </div>
            <div>
              <Label htmlFor="c-os">Operating system</Label>
              <Select id="c-os" value={f.os} onChange={(e) => setF({ ...f, os: e.target.value })}>
                <option value="linux">Linux</option>
                <option value="macos">macOS</option>
                <option value="windows">Windows</option>
              </Select>
            </div>
            <div>
              <Label htmlFor="c-coord">Coordinator address</Label>
              <Input id="c-coord" value={f.coordinator} onChange={(e) => setF({ ...f, coordinator: e.target.value })} />
            </div>
            <div>
              <Label htmlFor="c-fp" hint="printed when the coordinator starts">
                Certificate fingerprint
              </Label>
              <Input id="c-fp" className="font-mono text-xs" value={f.fingerprint} onChange={(e) => setF({ ...f, fingerprint: e.target.value })} />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div>
                <Label htmlFor="c-slots" hint="default: all cores">
                  Slots
                </Label>
                <Input id="c-slots" inputMode="numeric" value={f.slots} onChange={(e) => setF({ ...f, slots: e.target.value.replace(/\D/g, "") })} />
              </div>
              <div>
                <Label htmlFor="c-mem" hint="MB">
                  Memory
                </Label>
                <Input id="c-mem" inputMode="numeric" value={f.memory} onChange={(e) => setF({ ...f, memory: e.target.value.replace(/\D/g, "") })} />
              </div>
            </div>
            <div>
              <Label htmlFor="c-tags" hint="jobs can require these">
                Tags
              </Label>
              <Input id="c-tags" placeholder="gpu, blender" value={f.tags} onChange={(e) => setF({ ...f, tags: e.target.value })} />
            </div>
            <div>
              <Label htmlFor="c-gpus" hint="default: all">
                GPUs to offer
              </Label>
              <Input id="c-gpus" placeholder="0,2" value={f.gpus} onChange={(e) => setF({ ...f, gpus: e.target.value.replace(/[^\d,]/g, "") })} />
            </div>
          </form>
        </Panel>
        <div className="space-y-4">
          <ol className="space-y-4">
            {steps.map((s, i) => (
              <li key={i}>
                <Panel
                  title={
                    <span className="inline-flex items-center gap-2">
                      <span className="grid size-5 place-items-center rounded-full border border-line-strong font-mono text-2xs text-muted">{i + 1}</span>
                      {s.title}
                    </span>
                  }
                  actions={
                    <Button size="sm" variant="ghost" onClick={() => copy(i, s.code)}>
                      {copied === String(i) ? <Check size={13} /> : <Copy size={13} />} Copy
                    </Button>
                  }
                >
                  <Code>{s.code}</Code>
                </Panel>
              </li>
            ))}
          </ol>
          <Caveat>
            Each machine gets its own revocable token. The token is printed once on the coordinator and never passes through the Studio. Revoke it with <code className="font-mono text-xs">cmesh token revoke {name}</code>.
          </Caveat>
          <p className="text-sm text-muted">The new computer appears on the Infrastructure page as soon as it connects.</p>
        </div>
      </div>
    </>
  );
}
