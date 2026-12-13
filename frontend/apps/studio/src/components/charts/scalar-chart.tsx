"use client";
import { useCallback } from "react";
import { baseOption, EChart, type ChartTokens } from "./echart";

/**
 * A training scalar over steps, with optional markers at finding steps.
 * Lines are ink; a finding marker takes its severity colour, because it is
 * evidence.
 */
export function ScalarChart({
  series,
  markers = [],
  height = 200,
  label,
  log,
}: {
  series: { name: string; steps: number[]; values: number[]; dashed?: boolean }[];
  markers?: { step: number; severity: "error" | "warning" | "info"; title: string }[];
  height?: number;
  label: string;
  log?: boolean;
}) {
  const build = useCallback(
    (t: ChartTokens) => {
      const base = baseOption(t) as Record<string, unknown>;
      const sevColor = { error: t.fail, warning: t.inconclusive, info: t.muted };
      return {
        ...base,
        legend: series.length > 1 ? { top: 0, right: 0, icon: "rect", itemWidth: 12, itemHeight: 2, textStyle: { color: t.muted, fontSize: 11 } } : undefined,
        grid: { left: 8, right: 12, top: series.length > 1 ? 26 : 12, bottom: 4, containLabel: true },
        xAxis: { ...(base.xAxis as object), type: "value", min: "dataMin", max: "dataMax" },
        yAxis: { ...(base.yAxis as object), type: log ? "log" : "value", scale: true },
        series: series.map((s, i) => ({
          name: s.name,
          type: "line",
          showSymbol: s.steps.length < 12,
          symbolSize: 4,
          data: s.steps.map((x, j) => [x, s.values[j]]),
          lineStyle: { width: 1.5, color: i === 0 ? t.ink : t.muted, type: s.dashed ? [4, 3] : "solid" },
          itemStyle: { color: i === 0 ? t.ink : t.muted },
          markLine:
            i === 0 && markers.length
              ? {
                  symbol: "none",
                  silent: false,
                  label: { show: false },
                  data: markers.map((m) => ({ xAxis: m.step, name: m.title, lineStyle: { color: sevColor[m.severity], type: [3, 3], width: 1 } })),
                }
              : undefined,
        })),
      };
    },
    [series, markers, log],
  );
  return <EChart build={build} height={height} ariaLabel={label} />;
}
