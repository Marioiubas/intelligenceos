"use client";
/**
 * Thin Apache ECharts wrapper. Charts read the design tokens at render time,
 * so they follow light/dark themes; series colours are ink greys unless the
 * series is a verdict. Only the modules we use are registered.
 */
import { BarChart, LineChart } from "echarts/charts";
import { GridComponent, LegendComponent, MarkAreaComponent, MarkLineComponent, TooltipComponent } from "echarts/components";
import * as echarts from "echarts/core";
import type { EChartsCoreOption } from "echarts/core";
import { SVGRenderer } from "echarts/renderers";
import { useTheme } from "next-themes";
import { useEffect, useRef } from "react";

echarts.use([LineChart, BarChart, GridComponent, TooltipComponent, LegendComponent, MarkLineComponent, MarkAreaComponent, SVGRenderer]);

export interface ChartTokens {
  ink: string;
  ink2: string;
  muted: string;
  faint: string;
  line: string;
  surface: string;
  pass: string;
  fail: string;
  inconclusive: string;
  font: string;
  mono: string;
}

function tokens(): ChartTokens {
  const s = getComputedStyle(document.documentElement);
  const v = (n: string) => s.getPropertyValue(n).trim();
  return {
    ink: v("--ink"),
    ink2: v("--ink-2"),
    muted: v("--muted"),
    faint: v("--faint"),
    line: v("--line"),
    surface: v("--raised"),
    pass: v("--pass"),
    fail: v("--fail"),
    inconclusive: v("--inconclusive"),
    font: getComputedStyle(document.body).fontFamily,
    mono: v("--font-plex-mono") || "monospace",
  };
}

/** Shared axis/tooltip styling. */
export function baseOption(t: ChartTokens): EChartsCoreOption {
  const axis = {
    axisLine: { lineStyle: { color: t.line } },
    axisTick: { show: false },
    axisLabel: { color: t.muted, fontSize: 11, fontFamily: t.font },
    splitLine: { lineStyle: { color: t.line, type: [2, 3] } },
  };
  return {
    // Series draw in once; reduced motion gets the finished chart.
    animation: typeof window !== "undefined" && !matchMedia("(prefers-reduced-motion: reduce)").matches,
    animationDuration: 900,
    animationEasing: "cubicOut",
    animationDurationUpdate: 400,
    textStyle: { fontFamily: t.font },
    grid: { left: 8, right: 12, top: 16, bottom: 4, containLabel: true },
    tooltip: {
      trigger: "axis",
      backgroundColor: t.surface,
      borderColor: t.line,
      textStyle: { color: t.ink, fontSize: 12, fontFamily: t.font },
      axisPointer: { lineStyle: { color: t.faint } },
    },
    xAxis: { ...axis, splitLine: { show: false } },
    yAxis: axis,
  };
}

export function EChart({ build, height = 220, ariaLabel }: { build: (t: ChartTokens) => EChartsCoreOption; height?: number; ariaLabel: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const chart = useRef<echarts.ECharts | null>(null);
  const { resolvedTheme } = useTheme();

  useEffect(() => {
    if (!ref.current) return;
    chart.current = echarts.init(ref.current, undefined, { renderer: "svg" });
    const ro = new ResizeObserver(() => chart.current?.resize());
    ro.observe(ref.current);
    return () => {
      ro.disconnect();
      chart.current?.dispose();
      chart.current = null;
    };
  }, []);

  useEffect(() => {
    // wait a frame so theme CSS variables have applied
    const id = requestAnimationFrame(() => chart.current?.setOption(build(tokens()), { notMerge: true }));
    return () => cancelAnimationFrame(id);
  }, [build, resolvedTheme]);

  return <div ref={ref} role="img" aria-label={ariaLabel} style={{ height, width: "100%" }} />;
}
