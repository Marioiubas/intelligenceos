"use client";
import type { UseQueryResult } from "@tanstack/react-query";
import type { ReactNode } from "react";
import type { Sourced } from "@/lib/services/contract";
import { Skeleton } from "./primitives";
import { Unavailable } from "./status";

/**
 * Renders a Sourced<T> query: skeleton while loading, an explicit
 * "not connected" state when the engine is unavailable, an error with the
 * engine's own message, and otherwise the content.
 */
export function QueryView<T>({
  query,
  children,
  loading,
  unavailableTitle,
}: {
  query: UseQueryResult<Sourced<T>>;
  children: (data: T, meta: Sourced<T>) => ReactNode;
  loading?: ReactNode;
  unavailableTitle?: string;
}) {
  if (query.isLoading) return <>{loading ?? <Skeleton className="h-32" />}</>;
  if (query.error) return <Unavailable title="The engine returned an error" note={String((query.error as Error).message ?? query.error)} />;
  const s = query.data;
  if (!s) return null;
  if (s.source === "unavailable" || s.data == null) return <Unavailable title={unavailableTitle ?? "Not connected in live mode"} note={s.note} />;
  return <>{children(s.data, s)}</>;
}
