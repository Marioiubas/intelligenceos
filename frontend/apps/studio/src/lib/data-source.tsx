"use client";
/**
 * Which adapter the Studio reads from. Defaults to demo so the prototype is
 * navigable without any engine; "live" goes through /api/live.
 */
import { createContext, useCallback, useContext, useMemo, useSyncExternalStore, type ReactNode } from "react";
import { DEMO_ONLY } from "./demo-only";
import type { StudioApi } from "./services/contract";
import { liveApi } from "./services/live";
import { mockApi } from "./services/mock";

export type DataSource = "demo" | "live";
const KEY = "intelos-studio:data-source";
const listeners = new Set<() => void>();

function read(): DataSource {
  if (DEMO_ONLY || typeof window === "undefined") return "demo";
  return window.localStorage.getItem(KEY) === "live" ? "live" : "demo";
}

const Ctx = createContext<{ source: DataSource; setSource: (s: DataSource) => void; api: StudioApi } | null>(null);

export function DataSourceProvider({ children }: { children: ReactNode }) {
  const source = useSyncExternalStore(
    (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    read,
    () => "demo" as DataSource,
  );
  const setSource = useCallback((s: DataSource) => {
    if (DEMO_ONLY) return;
    window.localStorage.setItem(KEY, s);
    listeners.forEach((l) => l());
  }, []);
  const value = useMemo(() => ({ source, setSource, api: source === "live" ? liveApi : mockApi }), [source, setSource]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useDataSource() {
  const v = useContext(Ctx);
  if (!v) throw new Error("useDataSource outside DataSourceProvider");
  return v;
}
