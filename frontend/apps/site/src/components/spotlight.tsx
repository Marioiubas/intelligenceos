"use client";
import { useSyncExternalStore, type ReactNode } from "react";
import SpotlightCard from "./vendor/spotlight-card";

const subscribe = (cb: () => void) => {
  const o = new MutationObserver(cb);
  o.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  return () => o.disconnect();
};
const theme = () => (document.documentElement.dataset.theme === "dark" ? "dark" : "light");

/** A React Bits spotlight card on the site's surface and line tokens. */
export function Spotlight({ children, className }: { children: ReactNode; className?: string }) {
  const t = useSyncExternalStore(subscribe, theme, () => "light" as const);
  return (
    <SpotlightCard
      theme={t}
      intensity={t === "dark" ? 0.12 : 0.5}
      spotlightSize={320}
      borderGlow={0.8}
      className={className}
      style={{ ["--spotlight-card-surface" as string]: "var(--surface)", ["--spotlight-card-border" as string]: "var(--line)", ["--spotlight-card-shadow" as string]: "none" }}
    >
      {children}
    </SpotlightCard>
  );
}
