"use client";
import { useQuery, type UseQueryResult } from "@tanstack/react-query";
import { useDataSource } from "../data-source";
import type { StudioApi } from "../services/contract";

/**
 * useStudio("models") / useStudio("nsRun", id): a typed query over the active
 * adapter. The query key includes the data source, so demo and live results
 * never mix in the cache.
 */
export function useStudio<K extends keyof StudioApi>(
  op: K,
  ...args: Parameters<StudioApi[K]>
): UseQueryResult<Awaited<ReturnType<StudioApi[K]>>> {
  const { api, source } = useDataSource();
  type R = Awaited<ReturnType<StudioApi[K]>>;
  return useQuery<R>({
    queryKey: [source, op, ...args],
    queryFn: () => (api[op] as (...a: unknown[]) => Promise<R>)(...args),
    staleTime: source === "demo" ? Infinity : 15_000,
  });
}
