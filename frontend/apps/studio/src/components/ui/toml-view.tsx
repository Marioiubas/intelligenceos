import { Fragment } from "react";
import { cn } from "@/lib/cn";

/**
 * Read-only TOML with line numbers and light highlighting. Enough for
 * showing a policy file without loading an editor from a CDN.
 */
export function TomlView({ source, className }: { source: string; className?: string }) {
  const lines = source.replace(/\n$/, "").split("\n");
  return (
    <pre className={cn("overflow-auto rounded-control bg-sunken py-3 font-mono text-xs leading-5", className)}>
      <code>
        {lines.map((l, i) => (
          <div key={i} className="grid grid-cols-[3rem_1fr]">
            <span className="select-none pr-3 text-right text-faint" aria-hidden>
              {i + 1}
            </span>
            <span className="pr-4 whitespace-pre">{highlight(l)}</span>
          </div>
        ))}
      </code>
    </pre>
  );
}

function highlight(line: string) {
  const hash = line.search(/#(?=(?:[^"]*"[^"]*")*[^"]*$)/);
  const body = hash >= 0 ? line.slice(0, hash) : line;
  const comment = hash >= 0 ? line.slice(hash) : "";
  let main: React.ReactNode = body;
  const table = body.match(/^(\s*)(\[\[?[^\]]+\]\]?)(.*)$/);
  const kv = body.match(/^(\s*)([\w.-]+)(\s*=\s*)(.*)$/);
  if (table) main = <>{table[1]}<span className="font-medium text-ink">{table[2]}</span>{table[3]}</>;
  else if (kv)
    main = (
      <>
        {kv[1]}
        <span className="text-ink-2">{kv[2]}</span>
        <span className="text-faint">{kv[3]}</span>
        <span className="text-ink">{value(kv[4])}</span>
      </>
    );
  return (
    <Fragment>
      {main}
      {comment && <span className="text-muted italic">{comment}</span>}
    </Fragment>
  );
}

function value(v: string) {
  return v.split(/("[^"]*")/).map((p, i) => (p.startsWith('"') ? <span key={i} className="text-pass">{p}</span> : <Fragment key={i}>{p}</Fragment>));
}
