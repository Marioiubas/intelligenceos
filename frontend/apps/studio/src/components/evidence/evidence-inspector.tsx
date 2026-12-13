"use client";
/**
 * The Studio's signature interaction: every #seq anywhere in the product is
 * an EvidenceChip, and every chip opens this inspector on the record, its
 * hash, the hash it chains to, and its full detail.
 */
import { ArrowDown, Link2, ShieldCheck, X } from "lucide-react";
import { Dialog } from "radix-ui";
import { createContext, useCallback, useContext, useMemo, useState, type ReactNode } from "react";
import { cn } from "@/lib/cn";
import { useDataSource } from "@/lib/data-source";
import { absTime, relFor } from "@/lib/format";
import { useStudio } from "@/lib/hooks/use-studio";
import { ENGINE_LABEL, type Engine } from "@/lib/services/capabilities";
import type { Verdict } from "@/lib/services/schemas";
import { Button, Code, Field, Mono, Skeleton } from "../ui/primitives";
import { SourceStamp, Unavailable, VerdictBadge, VerdictGlyph, verdictText } from "../ui/status";

const Ctx = createContext<{ open: (seq: number) => void } | null>(null);

export function EvidenceProvider({ children }: { children: ReactNode }) {
  const [seq, setSeq] = useState<number | null>(null);
  const open = useCallback((s: number) => setSeq(s), []);
  const value = useMemo(() => ({ open }), [open]);
  return (
    <Ctx.Provider value={value}>
      {children}
      <Dialog.Root open={seq != null} onOpenChange={(o) => !o && setSeq(null)}>
        <Dialog.Portal>
          <Dialog.Overlay className="fixed inset-0 z-40 bg-ink/20 data-[state=open]:animate-[fade-in_120ms_ease-out]" />
          <Dialog.Content
            className="fixed inset-y-0 right-0 z-50 flex w-full max-w-[560px] flex-col border-l border-line bg-surface shadow-float focus:outline-none data-[state=open]:animate-[slide-in_160ms_cubic-bezier(.2,.8,.2,1)]"
            aria-describedby={undefined}
          >
            {seq != null && <Inspector seq={seq} onNavigate={setSeq} />}
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </Ctx.Provider>
  );
}

export function useEvidence() {
  const v = useContext(Ctx);
  if (!v) throw new Error("useEvidence outside EvidenceProvider");
  return v;
}

/** #seq → opens the inspector. Verdict glyph optional. */
export function EvidenceChip({ seq, verdict, className, label }: { seq: number; verdict?: Verdict; className?: string; label?: ReactNode }) {
  const { open } = useEvidence();
  return (
    <button
      type="button"
      onClick={(e) => {
        e.stopPropagation();
        open(seq);
      }}
      className={cn(
        "inline-flex h-5 items-center gap-1 rounded-[4px] border border-line bg-surface px-1.5 font-mono text-2xs text-ink-2 hover:border-ink hover:text-ink",
        className,
      )}
      aria-label={`Open evidence record ${seq}`}
    >
      {verdict && <VerdictGlyph verdict={verdict} className={cn("size-2.5", verdictText(verdict))} />}#{seq}
      {label && <span className="font-sans text-muted">{label}</span>}
    </button>
  );
}

function Inspector({ seq, onNavigate }: { seq: number; onNavigate: (s: number) => void }) {
  const { source } = useDataSource();
  const rec = useStudio("record", seq);
  const prev = useStudio("record", Math.max(seq - 1, 0));
  const verify = useStudio("verify");
  const r = rec.data?.data;
  const demo = rec.data?.source === "demo";

  return (
    <>
      <header className="flex items-start justify-between gap-3 border-b border-line px-5 py-4">
        <div className="min-w-0">
          <div className="flex items-center gap-2 text-xs text-muted">
            <span>Evidence record</span>
            <SourceStamp source={rec.data?.source} note={rec.data?.note} />
          </div>
          <Dialog.Title className="mt-1 flex items-center gap-2 text-lg font-semibold tracking-tight">
            <Mono>#{seq}</Mono>
            {r && <VerdictBadge verdict={r.status} />}
          </Dialog.Title>
        </div>
        <Dialog.Close asChild>
          <button className="rounded-control p-1.5 text-muted hover:bg-sunken hover:text-ink" aria-label="Close inspector">
            <X size={16} />
          </button>
        </Dialog.Close>
      </header>

      <div className="scrollbar-thin flex-1 space-y-5 overflow-y-auto px-5 py-5">
        {rec.isLoading && <Skeleton className="h-40" />}
        {rec.data?.source === "unavailable" && <Unavailable note={rec.data.note} />}
        {rec.error && <Unavailable title="Could not read the record" note={String(rec.error)} />}
        {r && (
          <>
            <p className="text-md leading-snug text-ink">{r.title}</p>
            <dl className="grid grid-cols-2 gap-x-6 gap-y-3">
              <Field label="Source">{ENGINE_LABEL[r.source as Engine] ?? r.source}</Field>
              <Field label="Kind">
                <Mono>{r.kind}</Mono>
              </Field>
              <Field label="Subject">
                <Mono>{r.subject}</Mono>
              </Field>
              <Field label="Recorded">
                <span title={absTime(r.recorded_at)}>{relFor(r.recorded_at, demo)}</span>
              </Field>
            </dl>

            {/* The chain, drawn: previous hash → this record's hash */}
            <section aria-label="Hash chain" className="rounded-panel border border-line">
              <div className="flex items-center justify-between border-b border-line px-3 py-2 text-xs text-muted">
                <span className="inline-flex items-center gap-1.5">
                  <Link2 size={13} /> Hash chain
                </span>
                {verify.data?.data && (
                  <span className={cn("inline-flex items-center gap-1", verify.data.data.ok ? "text-pass" : "text-fail")}>
                    <ShieldCheck size={13} />
                    {verify.data.data.ok ? `Chain intact · ${verify.data.data.records} records` : `Chain broken: ${verify.data.data.error}`}
                  </span>
                )}
              </div>
              <ol className="space-y-0 px-3 py-3 font-mono text-2xs">
                {seq > 1 && (
                  <li>
                    <button className="w-full rounded-control px-2 py-1.5 text-left text-muted hover:bg-sunken" onClick={() => onNavigate(seq - 1)}>
                      <span className="text-faint">#{seq - 1}</span> {prev.data?.data?.hash ? prev.data.data.hash : "…"}
                    </button>
                    <ArrowDown size={12} className="mx-3 my-0.5 text-faint" aria-hidden />
                  </li>
                )}
                <li className="rounded-control border border-line bg-sunken/60 px-2 py-1.5">
                  <div className="text-faint">prev_hash</div>
                  <div className="break-all text-ink-2">{r.prev_hash}</div>
                  <div className="mt-1.5 text-faint">hash</div>
                  <div className="break-all text-ink">{r.hash}</div>
                  {r.payload_sha256 && (
                    <>
                      <div className="mt-1.5 text-faint">payload_sha256</div>
                      <div className="break-all text-ink-2">{r.payload_sha256}</div>
                    </>
                  )}
                </li>
              </ol>
              {demo && <p className="border-t border-line px-3 py-2 text-2xs text-muted">Demo hashes are illustrative, not SHA-256 of real payloads.</p>}
            </section>

            <section>
              <h3 className="mb-1.5 text-xs font-medium text-muted">Detail</h3>
              <Code className="max-h-72">{JSON.stringify(r.detail, null, 2)}</Code>
            </section>

            <section>
              <h3 className="mb-1.5 text-xs font-medium text-muted">Reproduce on the command line</h3>
              <Code>{`intelos show ${seq}${source === "live" ? "" : "   # in your own workspace"}\nintelos verify`}</Code>
            </section>
          </>
        )}
      </div>
      <footer className="flex items-center justify-between border-t border-line px-5 py-3">
        <Button size="sm" variant="ghost" disabled={seq <= 1} onClick={() => onNavigate(seq - 1)}>
          Previous record
        </Button>
        <Button size="sm" variant="ghost" onClick={() => onNavigate(seq + 1)}>
          Next record
        </Button>
      </footer>
    </>
  );
}
