"use client";
import { Mark } from "@intelos/brand";
import { Command } from "cmdk";
import { CornerDownLeft, Menu, Monitor, Moon, Search, Sun, X } from "lucide-react";
import { Dialog } from "radix-ui";
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useTheme } from "next-themes";
import { animate } from "animejs";
import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";

const noopSubscribe = () => () => {};
import { cn } from "@/lib/cn";
import { useDataSource } from "@/lib/data-source";
import { DEMO_ONLY } from "@/lib/demo-only";
import { useEvidence } from "../evidence/evidence-inspector";
import { Kbd, Tip } from "../ui/primitives";
import { ALL_NAV, NAV, SECONDARY, type NavItem } from "./nav";

const isActive = (path: string, href: string) => (href === "/" ? path === "/" : path === href || path.startsWith(href + "/"));

function NavLink({ item, onNavigate }: { item: NavItem; onNavigate?: () => void }) {
  const path = usePathname();
  const active = isActive(path, item.href);
  const Icon = item.icon;
  return (
    <Link
      href={item.href}
      onClick={onNavigate}
      aria-current={active ? "page" : undefined}
      className={cn(
        "group flex h-8 items-center gap-2.5 rounded-control px-2 text-sm transition-colors",
        active ? "bg-surface font-medium text-ink shadow-[inset_0_0_0_1px_var(--line)]" : "text-ink-2 hover:bg-sunken hover:text-ink",
      )}
    >
      <Icon size={15} className={cn("shrink-0", active ? "text-ink" : "text-muted group-hover:text-ink-2")} aria-hidden />
      <span className="truncate">{item.label}</span>
      {(item.maturity === "design-only" || item.maturity === "review-gated") && (
        <span
          className={cn("ml-auto size-1.5 shrink-0 rounded-full", item.maturity === "review-gated" ? "bg-fail" : "border border-faint")}
          title={item.maturity === "review-gated" ? "Review-gated: not operational" : "Design only"}
          aria-label={item.maturity === "review-gated" ? "review-gated" : "design only"}
        />
      )}
    </Link>
  );
}

/** A marker that slides to the active page with anime.js when you navigate. */
function useActiveMarker() {
  const list = useRef<HTMLDivElement>(null);
  const marker = useRef<HTMLSpanElement>(null);
  const path = usePathname();
  const placed = useRef(false);
  useEffect(() => {
    const box = list.current;
    const m = marker.current;
    if (!box || !m) return;
    const link = box.querySelector<HTMLElement>("a[aria-current=page]");
    if (!link) {
      m.style.opacity = "0";
      placed.current = false;
      return;
    }
    const y = link.offsetTop + (link.offsetHeight - 16) / 2;
    const still = !placed.current || matchMedia("(prefers-reduced-motion: reduce)").matches;
    placed.current = true;
    if (still) {
      m.style.transform = `translateY(${y}px)`;
      m.style.opacity = "1";
      return;
    }
    const a = animate(m, { translateY: y, scaleY: [1, 1.9, 1], opacity: 1, duration: 520, ease: "outExpo" });
    return () => {
      a.pause();
    };
  }, [path]);
  return { list, marker };
}

function Sidebar({ onNavigate }: { onNavigate?: () => void }) {
  const { source } = useDataSource();
  const demo = source === "demo";
  const { list, marker } = useActiveMarker();
  return (
    <nav aria-label="Studio" className="flex h-full flex-col">
      <div className="flex h-12 items-center gap-2 px-4">
        <Mark size={18} className="text-ink" />
        <span className="text-sm font-semibold tracking-tight">Noetform</span>
        <span className="text-sm text-muted">Studio</span>
        <span className="ml-auto rounded-[4px] border border-line px-1 font-mono text-2xs text-muted">0.1</span>
      </div>
      <div className="px-3 pb-2">
        <div className="flex items-center gap-2 rounded-control border border-line bg-surface px-2 py-1.5">
          <span className="grid size-5 place-items-center rounded-[4px] bg-ink text-2xs font-semibold text-paper">{demo ? "N" : "W"}</span>
          <div className="min-w-0 leading-tight">
            <div className="truncate text-xs font-medium">{demo ? "Northwind Freight" : "Local workspace"}</div>
            <div className="truncate text-2xs text-muted">{demo ? "Demonstration organisation" : "Read through the Studio server"}</div>
          </div>
        </div>
      </div>
      <div ref={list} className="scrollbar-thin relative flex-1 space-y-4 overflow-y-auto px-3 py-2">
        <span ref={marker} aria-hidden className="pointer-events-none absolute top-0 left-1 z-10 h-4 w-[3px] rounded-full bg-ink opacity-0" />
        {NAV.map((g) => (
          <div key={g.group}>
            <div className="mb-1 px-2 text-2xs font-medium text-faint">{g.group}</div>
            <div className="space-y-px">
              {g.items.map((i) => (
                <NavLink key={i.href} item={i} onNavigate={onNavigate} />
              ))}
            </div>
          </div>
        ))}
      </div>
      <div className="space-y-px border-t border-line px-3 py-2">
        {SECONDARY.map((i) => (
          <NavLink key={i.href} item={i} onNavigate={onNavigate} />
        ))}
      </div>
    </nav>
  );
}

function SourceToggle() {
  const { source, setSource } = useDataSource();
  if (DEMO_ONLY) {
    return (
      <Tip content="This public demo runs on synthetic demonstration data only. Live workspaces are available to pilot customers.">
        <span className="inline-flex h-7 items-center rounded-control border border-line bg-surface px-2.5 text-xs font-medium text-muted">Public demo</span>
      </Tip>
    );
  }
  return (
    <div role="radiogroup" aria-label="Data source" className="inline-flex h-7 items-center rounded-control border border-line bg-surface p-0.5 text-xs">
      {(["demo", "live"] as const).map((s) => (
        <Tip key={s} content={s === "demo" ? "Synthetic demonstration data. Works without any engine." : "Read your real workspace through the Studio server's bridge. Unconnected engines show as not connected."}>
          <button
            role="radio"
            aria-checked={source === s}
            onClick={() => setSource(s)}
            className={cn("h-full rounded-[3px] px-2.5 font-medium capitalize", source === s ? "bg-ink text-paper" : "text-muted hover:text-ink")}
          >
            {s}
          </button>
        </Tip>
      ))}
    </div>
  );
}

function ThemeToggle() {
  const { theme, setTheme } = useTheme();
  // false during server render and hydration, true after: the theme is only known on the client.
  const mounted = useSyncExternalStore(noopSubscribe, () => true, () => false);
  const next = theme === "light" ? "dark" : theme === "dark" ? "system" : "light";
  const Icon = !mounted ? Monitor : theme === "light" ? Sun : theme === "dark" ? Moon : Monitor;
  return (
    <Tip content={`Theme: ${mounted ? theme : "system"}. Switch to ${next}.`}>
      <button onClick={() => setTheme(next)} className="grid size-7 place-items-center rounded-control text-muted hover:bg-sunken hover:text-ink" aria-label={`Switch theme to ${next}`}>
        <Icon size={15} />
      </button>
    </Tip>
  );
}

function CommandPalette({ open, setOpen }: { open: boolean; setOpen: (o: boolean) => void }) {
  const router = useRouter();
  const { setTheme } = useTheme();
  const { setSource } = useDataSource();
  const { open: openEvidence } = useEvidence();
  const [q, setQ] = useState("");
  const go = (fn: () => void) => {
    fn();
    setOpen(false);
    setQ("");
  };
  const seq = /^#?(\d{1,6})$/.exec(q.trim())?.[1];

  return (
    <Dialog.Root open={open} onOpenChange={setOpen}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-ink/25" />
        <Dialog.Content className="fixed top-[14vh] left-1/2 z-50 w-[min(640px,calc(100vw-24px))] -translate-x-1/2 overflow-hidden rounded-panel border border-line bg-raised shadow-float" aria-describedby={undefined}>
          <Dialog.Title className="sr-only">Command palette</Dialog.Title>
          <Command label="Command palette" className="flex flex-col" loop>
            <div className="flex items-center gap-2 border-b border-line px-3">
              <Search size={15} className="text-muted" aria-hidden />
              <Command.Input value={q} onValueChange={setQ} placeholder="Go to a page, run a command, or type #12 to open a record" className="h-11 flex-1 bg-transparent text-sm outline-none placeholder:text-faint" />
              <Kbd>esc</Kbd>
            </div>
            <Command.List className="scrollbar-thin max-h-[52vh] overflow-y-auto p-1.5">
              <Command.Empty className="px-3 py-6 text-sm text-muted">No match. Try a page name, or a record number like #12.</Command.Empty>
              {seq && (
                <Command.Group heading="Evidence" className="cmdk-group">
                  <PaletteItem onSelect={() => go(() => openEvidence(Number(seq)))} value={`open record ${seq}`}>
                    Open evidence record #{seq}
                  </PaletteItem>
                </Command.Group>
              )}
              <Command.Group heading="Pages" className="cmdk-group">
                {ALL_NAV.map((i) => (
                  <PaletteItem key={i.href} value={`${i.label} ${i.keywords ?? ""}`} onSelect={() => go(() => router.push(i.href))}>
                    <i.icon size={15} className="text-muted" aria-hidden />
                    {i.label}
                  </PaletteItem>
                ))}
              </Command.Group>
              <Command.Group heading="Actions" className="cmdk-group">
                <PaletteItem value="register a model" onSelect={() => go(() => router.push("/models?register=1"))}>Register a model</PaletteItem>
                <PaletteItem value="connect a computer worker" onSelect={() => go(() => router.push("/infrastructure/connect"))}>Connect a computer to the mesh</PaletteItem>
                <PaletteItem value="verify ledger chain" onSelect={() => go(() => router.push("/ledger?verify=1"))}>Verify the evidence chain</PaletteItem>
                {!DEMO_ONLY && <PaletteItem value="use demo data" onSelect={() => go(() => setSource("demo"))}>Use demo data</PaletteItem>}
                {!DEMO_ONLY && <PaletteItem value="use live data" onSelect={() => go(() => setSource("live"))}>Use live data</PaletteItem>}
                <PaletteItem value="theme light" onSelect={() => go(() => setTheme("light"))}>Light theme</PaletteItem>
                <PaletteItem value="theme dark" onSelect={() => go(() => setTheme("dark"))}>Dark theme</PaletteItem>
                <PaletteItem value="theme system" onSelect={() => go(() => setTheme("system"))}>System theme</PaletteItem>
              </Command.Group>
            </Command.List>
          </Command>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function PaletteItem({ children, onSelect, value }: { children: ReactNode; onSelect: () => void; value: string }) {
  return (
    <Command.Item value={value} onSelect={onSelect} className="flex h-9 cursor-pointer items-center gap-2.5 rounded-control px-2.5 text-sm text-ink-2 data-[selected=true]:bg-sunken data-[selected=true]:text-ink">
      {children}
      <CornerDownLeft size={13} className="ml-auto text-faint opacity-0 [[data-selected=true]>&]:opacity-100" aria-hidden />
    </Command.Item>
  );
}

export function AppShell({ children }: { children: ReactNode }) {
  const [palette, setPalette] = useState(false);
  const [mobileNav, setMobileNav] = useState(false);
  const router = useRouter();

  useEffect(() => {
    let g = false;
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      const typing = target.closest("input, textarea, select, [contenteditable=true], .monaco-editor");
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPalette((o) => !o);
        return;
      }
      if (typing) return;
      if (e.key === "/") {
        e.preventDefault();
        setPalette(true);
        return;
      }
      // g then a letter: Linear-style jumps
      if (e.key === "g") {
        g = true;
        setTimeout(() => (g = false), 900);
        return;
      }
      if (g) {
        const map: Record<string, string> = { o: "/", m: "/models", p: "/playground", t: "/training", e: "/evaluations", i: "/infrastructure", s: "/security", l: "/ledger" };
        if (map[e.key]) router.push(map[e.key]);
        g = false;
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [router]);

  return (
    <div className="flex min-h-dvh">
      <a href="#main" className="sr-only z-50 rounded-control bg-ink px-3 py-2 text-paper focus:not-sr-only focus:fixed focus:top-2 focus:left-2">
        Skip to content
      </a>
      <aside className="sticky top-0 hidden h-dvh w-[232px] shrink-0 border-r border-line bg-paper lg:block">
        <Sidebar />
      </aside>
      <Dialog.Root open={mobileNav} onOpenChange={setMobileNav}>
        <Dialog.Portal>
          <Dialog.Overlay className="fixed inset-0 z-40 bg-ink/25 lg:hidden" />
          <Dialog.Content className="fixed inset-y-0 left-0 z-50 w-[260px] border-r border-line bg-paper lg:hidden" aria-describedby={undefined}>
            <Dialog.Title className="sr-only">Navigation</Dialog.Title>
            <Dialog.Close className="absolute top-3 right-3 rounded-control p-1 text-muted hover:text-ink" aria-label="Close navigation">
              <X size={16} />
            </Dialog.Close>
            <Sidebar onNavigate={() => setMobileNav(false)} />
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>

      <div className="flex min-w-0 flex-1 flex-col">
        <header className="sticky top-0 z-30 flex h-12 items-center gap-2 border-b border-line bg-paper/90 px-3 backdrop-blur-sm sm:px-5">
          <button className="rounded-control p-1.5 text-muted hover:bg-sunken hover:text-ink lg:hidden" onClick={() => setMobileNav(true)} aria-label="Open navigation">
            <Menu size={16} />
          </button>
          <button
            onClick={() => setPalette(true)}
            className="flex h-7 min-w-0 flex-1 items-center gap-2 rounded-control border border-line bg-surface px-2.5 text-left text-xs text-faint hover:border-line-strong sm:max-w-[340px]"
            aria-label="Open command palette"
          >
            <Search size={13} aria-hidden />
            <span className="flex-1 truncate">Search pages, records, commands</span>
            <Kbd className="hidden sm:inline-flex">⌘K</Kbd>
          </button>
          <div className="ml-auto flex shrink-0 items-center gap-2">
            <SourceToggle />
            <ThemeToggle />
          </div>
        </header>
        <main id="main" className="min-w-0 flex-1 px-3 py-6 sm:px-6 lg:px-8">
          <div className="mx-auto max-w-[1280px]">{children}</div>
        </main>
      </div>
      <CommandPalette open={palette} setOpen={setPalette} />
    </div>
  );
}
