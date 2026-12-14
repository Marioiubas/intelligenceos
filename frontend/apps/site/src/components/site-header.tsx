"use client";
import { BRAND, Wordmark } from "@intelos/brand";
import { Menu, X } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useState } from "react";
import { NAV } from "@/lib/site";

export function SiteHeader() {
  const path = usePathname();
  const [open, setOpen] = useState(false);
  return (
    <header className="sticky top-0 z-40 border-b border-line bg-paper/90 backdrop-blur-sm">
      <div className="mx-auto flex h-16 max-w-[1200px] items-center gap-8 px-5 sm:px-8">
        <Link href="/" className="text-ink" aria-label={`${BRAND.name} home`}>
          <Wordmark />
        </Link>
        <nav aria-label="Main" className="hidden items-center gap-6 md:flex">
          {NAV.map((n) => (
            <Link key={n.href} href={n.href} aria-current={path === n.href ? "page" : undefined} className="text-[15px] text-ink-2 hover:text-ink aria-[current=page]:text-ink aria-[current=page]:underline aria-[current=page]:underline-offset-8">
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
