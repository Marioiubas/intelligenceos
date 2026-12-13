"use client";
import { EvidenceChip } from "@/components/evidence/evidence-inspector";
import { IntervalBar } from "@/components/evidence/interval-bar";
import { PageHeader } from "@/components/shell/page-header";
import { Button, Code, Figure, Input, Kbd, Label, Panel, Select } from "@/components/ui/primitives";
import { Caveat, DemoStamp, LocationTag, MaturityBadge, SeverityBadge, Unavailable, VerdictBadge } from "@/components/ui/status";
import type { Maturity } from "@/lib/services/capabilities";
import type { Location, Verdict } from "@/lib/services/schemas";

const SURFACES = ["paper", "surface", "sunken", "raised", "line", "line-strong"];
const INKS = ["ink", "ink-2", "muted", "faint"];
const SIGNALS = ["pass", "fail", "inconclusive", "info", "focus"];
const TYPE = ["6xl", "4xl", "2xl", "xl", "lg", "md", "base", "sm", "xs", "2xs"];
const VERDICTS: Verdict[] = ["pass", "fail", "inconclusive", "info"];
const LOCATIONS: Location[] = ["owned", "confidential", "external"];
const MATURITIES: Maturity[] = ["live", "bridge", "experimental", "design-only", "review-gated"];

function Swatch({ name }: { name: string }) {
  return (
    <div className="flex items-center gap-2.5">
      <span className="size-8 shrink-0 rounded-control border border-line" style={{ background: `var(--${name})` }} />
      <code className="font-mono text-xs text-ink-2">--{name}</code>
    </div>
  );
}

export default function DesignSystem() {
  return (
    <>
      <PageHeader
        title="Design system"
        description="The tokens and components the Studio is built from, rendered live in the current theme. The rule behind all of it: colour means evidence. The interface is graphite and paper; hue appears only for a verdict, a severity or keyboard focus."
      />
      <div className="space-y-5">
        <div className="grid gap-5 lg:grid-cols-3">
          <Panel title="Surfaces">
            <div className="space-y-2">{SURFACES.map((s) => <Swatch key={s} name={s} />)}</div>
          </Panel>
          <Panel title="Text">
            <div className="space-y-2">{INKS.map((s) => <Swatch key={s} name={s} />)}</div>
          </Panel>
          <Panel title="Signals" description="Never decoration. If something is coloured, it is a verdict, a severity or focus.">
            <div className="space-y-2">{SIGNALS.map((s) => <Swatch key={s} name={s} />)}</div>
          </Panel>
        </div>

        <Panel title="Type" description="Schibsted Grotesk for the interface, IBM Plex Mono for identifiers, digests and commands. Figures are tabular where they line up in columns.">
          <div className="space-y-2">
            {TYPE.map((t) => (
              <div key={t} className="flex items-baseline gap-4">
                <code className="w-12 shrink-0 font-mono text-2xs text-faint">{t}</code>
                <span className="truncate text-ink" style={{ fontSize: `var(--text-${t})` }}>
                  Evidence first
                </span>
              </div>
            ))}
            <div className="flex items-baseline gap-4 pt-2">
              <code className="w-12 shrink-0 font-mono text-2xs text-faint">mono</code>
              <span className="font-mono text-sm text-ink">sha256:9b1e44c07a2f · intelos verify · #12</span>
            </div>
          </div>
        </Panel>

        <div className="grid gap-5 lg:grid-cols-2">
          <Panel title="Verdicts" description="Shape and word carry the meaning; colour repeats it. Readable in greyscale and by colour-blind users.">
            <div className="flex flex-wrap gap-2">{VERDICTS.map((v) => <VerdictBadge key={v} verdict={v} />)}</div>
            <div className="mt-4 flex flex-wrap gap-2">{(["critical", "high", "medium", "low", "info"] as const).map((s) => <SeverityBadge key={s} severity={s} />)}</div>
          </Panel>
          <Panel title="Where a request runs" description="Locations are patterns, not hues: solid for your hardware, hatched for a confidential provider, outline for an external API.">
            <div className="flex flex-wrap gap-3">{LOCATIONS.map((l) => <LocationTag key={l} location={l} />)}</div>
          </Panel>
        </div>

        <div className="grid gap-5 lg:grid-cols-2">
          <Panel title="Evidence" description="Any #number opens the record it refers to. The interval bar shows a score, its 95% interval and the threshold it must clear.">
            <div className="flex flex-wrap items-center gap-2">
              <EvidenceChip seq={2} verdict="fail" />
              <EvidenceChip seq={4} verdict="pass" />
              <EvidenceChip seq={12} />
            </div>
            <div className="mt-5 space-y-4">
              <IntervalBar score={0.91} low={0.86} high={0.95} threshold={0.8} verdict="pass" />
              <IntervalBar score={0.83} low={0.74} high={0.89} threshold={0.85} verdict="inconclusive" />
              <IntervalBar score={0.62} low={0.55} high={0.69} threshold={0.8} verdict="fail" />
            </div>
          </Panel>
          <Panel title="Maturity" description="Every page states what is real. Badges come from the capability register.">
            <div className="flex flex-wrap gap-2">{MATURITIES.map((m) => <MaturityBadge key={m} maturity={m} />)}</div>
            <div className="mt-4 flex flex-wrap items-center gap-2">
              <DemoStamp />
            </div>
          </Panel>
        </div>

        <div className="grid gap-5 lg:grid-cols-2">
          <Panel title="Controls">
            <div className="flex flex-wrap gap-2">
              <Button variant="primary">Register model</Button>
              <Button variant="secondary">Verify chain</Button>
              <Button variant="ghost">Copy</Button>
              <Button variant="danger">Revoke token</Button>
              <Button variant="secondary" disabled>
                Not available
              </Button>
            </div>
            <div className="mt-4 grid gap-3 sm:grid-cols-2">
              <div>
                <Label htmlFor="ds-in" hint="hint text">
                  Label
                </Label>
                <Input id="ds-in" placeholder="qwen-0.5b" />
              </div>
              <div>
                <Label htmlFor="ds-sel">Select</Label>
                <Select id="ds-sel">
                  <option>confidential</option>
                </Select>
              </div>
            </div>
            <p className="mt-4 text-sm text-muted">
              Open anything with <Kbd>⌘K</Kbd> or <Kbd>/</Kbd>; jump with <Kbd>g</Kbd> then a letter.
            </p>
          </Panel>
          <Panel title="Figures and code">
            <div className="grid grid-cols-2 gap-4">
              <Figure value="83.8%" label="Served on your hardware" sub="152,480 of 181,904" />
              <Figure value="$412.37" label="Provider spend" />
            </div>
            <Code className="mt-4">{`intelos eval --task order-extraction --model qwen-0.5b`}</Code>
          </Panel>
        </div>

        <div className="grid gap-5 lg:grid-cols-3">
          <Caveat>Neutral caveat: limits of what a result means.</Caveat>
          <Caveat tone="warn">Warning: an assumption that changes the result.</Caveat>
          <Caveat tone="gate">Review gate: designed, not operational, not a protection.</Caveat>
        </div>
        <Panel title="Unavailable state">
          <Unavailable title="Not collected by ComputeMesh workers" note="Missing capabilities say so and stay empty. They never show estimated or simulated values." />
        </Panel>
      </div>
    </>
  );
}
