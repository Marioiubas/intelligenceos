"use client";
import { BRAND, Wordmark } from "@intelos/brand";
import { Menu, X } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { animate, stagger } from "animejs";
import { useState, type PointerEvent } from "react";
import { canMove } from "@/lib/motion";
import { NAV } from "@/lib/site";

/** The mark's cells press in, one after another, when the logo is hovered. */
function pressMark(e: PointerEvent<HTMLElement>) {
  if (e.pointerType !== "mouse" || !canMove()) return;
  animate(e.currentTarget.querySelectorAll("svg > rect, svg > path"), { scale: [1, 0.72, 1], duration: 520, delay: stagger(65), ease: "outQuad" });
}

export function SiteHeader() {
  const path = usePathname();
  const [open, setOpen] = useState(false);
  return (
    <header className="sticky top-0 z-40 border-b border-line bg-paper/90 backdrop-blur-sm">
      <div className="mx-auto flex h-16 max-w-[1720px] items-center gap-8 px-5">
        <Link href="/" onPointerEnter={pressMark} className="logo text-ink" aria-label={`${BRAND.name} home`}>
          <Wordmark />
        </Link>
        <nav aria-label="Main" className="hidden items-center gap-6 md:flex">
          {NAV.map((n) => (
            <Link key={n.href} href={n.href} aria-current={path === n.href ? "page" : undefined} className="nav-link text-[15px] text-ink-2 hover:text-ink aria-[current=page]:text-ink">
              {n.label}
            </Link>
          ))}
        </nav>
        <Link href="/company#pilot" className="ml-auto hidden rounded-control bg-ink px-4 py-2 text-[15px] font-medium text-paper hover:bg-ink-2 md:inline-block">
          Start a pilot
        </Link>
        <button className="ml-auto rounded-control p-2 md:hidden" aria-label={open ? "Close menu" : "Open menu"} aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? <X size={20} /> : <Menu size={20} />}
        </button>
      </div>
      {open && (
        <nav aria-label="Main" className="border-t border-line px-5 pb-4 md:hidden">
          {[...NAV, { href: "/company#pilot", label: "Start a pilot" }].map((n) => (
            <Link key={n.href} href={n.href} onClick={() => setOpen(false)} className="block border-b border-line py-3 text-lg text-ink">
              {n.label}
            </Link>
          ))}
        </nav>
      )}
    </header>
  );
}
