"use client";
import { Tabs as RTabs, Tooltip as RTooltip } from "radix-ui";
import { useEntrance } from "@/components/motion/motion";
import { forwardRef, useRef, type ButtonHTMLAttributes, type HTMLAttributes, type InputHTMLAttributes, type ReactNode, type SelectHTMLAttributes, type TextareaHTMLAttributes } from "react";
import { cn } from "@/lib/cn";

/* ───────────── Button ───────────── */

type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";
const BTN: Record<ButtonVariant, string> = {
  primary: "bg-ink text-paper hover:bg-ink-2 border border-ink",
  secondary: "bg-surface text-ink border border-line hover:border-line-strong hover:bg-sunken/60",
  ghost: "text-ink-2 hover:bg-sunken hover:text-ink border border-transparent",
  danger: "bg-surface text-fail border border-line hover:border-fail",
};

export const Button = forwardRef<HTMLButtonElement, ButtonHTMLAttributes<HTMLButtonElement> & { variant?: ButtonVariant; size?: "sm" | "md" }>(
  function Button({ variant = "secondary", size = "md", className, ...p }, ref) {
    return (
      <button
        ref={ref}
        className={cn(
          "inline-flex items-center justify-center gap-1.5 rounded-control font-medium whitespace-nowrap transition-colors disabled:opacity-45 disabled:pointer-events-none",
          size === "sm" ? "h-7 px-2.5 text-xs" : "h-8 px-3 text-sm",
          BTN[variant],
          className,
        )}
        {...p}
      />
    );
  },
);

/* ───────────── Text helpers ───────────── */

export function Mono({ className, ...p }: HTMLAttributes<HTMLSpanElement>) {
  return <span className={cn("font-mono text-[0.92em] tracking-tight", className)} {...p} />;
}

export function Kbd({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <kbd className={cn("inline-flex h-[18px] min-w-[18px] items-center justify-center rounded-[4px] border border-line bg-surface px-1 font-mono text-2xs text-muted", className)}>
      {children}
    </kbd>
  );
}

export function Code({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <pre className={cn("scrollbar-thin overflow-x-auto rounded-control border border-line bg-sunken px-3 py-2.5 font-mono text-xs leading-relaxed text-ink-2", className)}>
      {children}
    </pre>
  );
}

/* ───────────── Containers ───────────── */

export function Panel({
  title,
  description,
  actions,
  children,
  className,
  bodyClassName,
  flush,
  id,
}: {
  title?: ReactNode;
  description?: ReactNode;
  actions?: ReactNode;
  children: ReactNode;
  className?: string;
  bodyClassName?: string;
  flush?: boolean;
  id?: string;
}) {
  const ref = useRef<HTMLElement>(null);
  useEntrance(ref);
  return (
    <section ref={ref} data-enter="" id={id} className={cn("rounded-panel border border-line bg-surface", className)} aria-labelledby={id && title ? `${id}-title` : undefined}>
      {(title || actions) && (
        <header className="flex items-start justify-between gap-3 border-b border-line px-4 py-3">
          <div className="min-w-0">
            {title && (
              <h2 id={id ? `${id}-title` : undefined} className="text-sm font-semibold text-ink">
                {title}
              </h2>
            )}
            {description && <p className="mt-0.5 text-xs text-muted">{description}</p>}
          </div>
          {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
        </header>
      )}
      <div className={cn(!flush && "p-4", bodyClassName)}>{children}</div>
    </section>
  );
}

/** A label/value pair for detail lists. */
export function Field({ label, children, className }: { label: ReactNode; children: ReactNode; className?: string }) {
  return (
    <div className={cn("min-w-0", className)}>
      <dt className="text-xs text-muted">{label}</dt>
      <dd className="mt-0.5 truncate text-sm text-ink">{children}</dd>
    </div>
  );
}

/** A figure with its unit and what it measures. Only for numbers that drive a decision. */
export function Figure({ value, label, sub, className }: { value: ReactNode; label: ReactNode; sub?: ReactNode; className?: string }) {
  return (
    <div className={cn("min-w-0", className)}>
      <div className="text-xs text-muted">{label}</div>
      <div className="mt-1 text-xl font-semibold tracking-tight text-ink tabular-nums">{value}</div>
      {sub && <div className="mt-0.5 text-xs text-muted">{sub}</div>}
    </div>
  );
}

export function Empty({ title, children, action, className }: { title: ReactNode; children?: ReactNode; action?: ReactNode; className?: string }) {
  return (
    <div className={cn("flex flex-col items-start gap-2 rounded-panel border border-dashed border-line-strong px-5 py-6", className)}>
      <div className="text-sm font-medium text-ink">{title}</div>
      {children && <div className="max-w-prose text-sm text-muted">{children}</div>}
      {action}
    </div>
  );
}

export function Skeleton({ className }: { className?: string }) {
  return <div className={cn("animate-pulse rounded-control bg-sunken", className)} aria-hidden />;
}

export function Divider({ className }: { className?: string }) {
  return <hr className={cn("border-line", className)} />;
}

/* ───────────── Form controls ───────────── */

const control = "h-8 w-full rounded-control border border-line bg-surface px-2.5 text-sm text-ink placeholder:text-faint hover:border-line-strong focus:border-focus focus:outline-none";

export const Input = forwardRef<HTMLInputElement, InputHTMLAttributes<HTMLInputElement>>(function Input({ className, ...p }, ref) {
  return <input ref={ref} className={cn(control, className)} {...p} />;
});

export const Select = forwardRef<HTMLSelectElement, SelectHTMLAttributes<HTMLSelectElement>>(function Select({ className, children, ...p }, ref) {
  return (
    <select ref={ref} className={cn(control, "appearance-none bg-[length:10px] bg-[right_10px_center] bg-no-repeat pr-7", className)} style={{ backgroundImage: "linear-gradient(45deg, transparent 50%, var(--muted) 50%), linear-gradient(135deg, var(--muted) 50%, transparent 50%)", backgroundSize: "4px 4px, 4px 4px", backgroundPosition: "calc(100% - 13px) 14px, calc(100% - 9px) 14px" }} {...p}>
      {children}
    </select>
  );
});

export const Textarea = forwardRef<HTMLTextAreaElement, TextareaHTMLAttributes<HTMLTextAreaElement>>(function Textarea({ className, ...p }, ref) {
  return <textarea ref={ref} className={cn(control, "h-auto min-h-20 py-2 leading-relaxed", className)} {...p} />;
});

export function Label({ children, htmlFor, hint }: { children: ReactNode; htmlFor?: string; hint?: ReactNode }) {
  return (
    <label htmlFor={htmlFor} className="mb-1 block text-xs font-medium text-ink-2">
      {children}
      {hint && <span className="ml-1.5 font-normal text-muted">{hint}</span>}
    </label>
  );
}

/* ───────────── Tabs ───────────── */

export function Tabs({ value, onValueChange, defaultValue, items, children, className }: {
  value?: string;
  onValueChange?: (v: string) => void;
  defaultValue?: string;
  items: { value: string; label: ReactNode; count?: number }[];
  children: ReactNode;
  className?: string;
}) {
  return (
    <RTabs.Root value={value} onValueChange={onValueChange} defaultValue={defaultValue ?? items[0]?.value} className={className}>
      <RTabs.List className="flex gap-0.5 border-b border-line" aria-label="Sections">
        {items.map((t) => (
          <RTabs.Trigger
            key={t.value}
            value={t.value}
            className="relative -mb-px inline-flex h-9 items-center gap-1.5 border-b-2 border-transparent px-3 text-sm text-muted hover:text-ink data-[state=active]:border-ink data-[state=active]:font-medium data-[state=active]:text-ink"
          >
            {t.label}
            {t.count != null && <span className="rounded-full bg-sunken px-1.5 text-2xs text-muted tabular-nums">{t.count}</span>}
          </RTabs.Trigger>
        ))}
      </RTabs.List>
      {children}
    </RTabs.Root>
  );
}
export const TabPanel = ({ value, children, className }: { value: string; children: ReactNode; className?: string }) => (
  <RTabs.Content value={value} className={cn("pt-4 focus-visible:outline-none", className)}>
    {children}
  </RTabs.Content>
);

/* ───────────── Tooltip ───────────── */

export function Tip({ content, children, side = "top" }: { content: ReactNode; children: ReactNode; side?: "top" | "bottom" | "left" | "right" }) {
  return (
    <RTooltip.Provider delayDuration={250}>
      <RTooltip.Root>
        <RTooltip.Trigger asChild>{children}</RTooltip.Trigger>
        <RTooltip.Portal>
          <RTooltip.Content side={side} sideOffset={6} className="z-50 max-w-72 rounded-control border border-line bg-raised px-2.5 py-1.5 text-xs leading-snug text-ink-2 shadow-float">
            {content}
          </RTooltip.Content>
        </RTooltip.Portal>
      </RTooltip.Root>
    </RTooltip.Provider>
  );
}
