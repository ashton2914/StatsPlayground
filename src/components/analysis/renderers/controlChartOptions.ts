import type { EChartsOption, LineSeriesOption } from "echarts";
import { getGraphTheme } from "@/graphCore/theme";
import type { ControlChartSeries } from "@/types/controlChart";
import { formatControlChartNumber } from "./controlChartDisplay";

interface ImrChartOptions {
  locale: string; legend: boolean; selected: Record<string, boolean>; navigator: boolean;
  xLabel: string; yLabel: string; signalIndices: Set<number>; lsl?: number | null; usl?: number | null;
  lslLabel: string; uslLabel: string;
}

export function controlChartOption(chart: ControlChartSeries, labels: { value: string; center: string; lower: string; upper: string; signal: string }, imr?: ImrChartOptions): EChartsOption {
  const theme = getGraphTheme();
  const line = (name: string, data: (number | null)[], color: string, dashed = false): LineSeriesOption => ({
    type: "line", name, data, showSymbol: !dashed, symbolSize: 5, clip: true,
    lineStyle: { color, type: dashed ? "dashed" : "solid", width: dashed ? 1 : 2 },
    itemStyle: { color }, connectNulls: false, emphasis: { focus: "series" },
  });
  return {
    animation: false, tooltip: { trigger: "axis", confine: true,
      ...(imr ? { valueFormatter: (v: unknown) => typeof v === "number" ? formatControlChartNumber(v, imr.locale) : String(v ?? "") } : {}) },
    legend: { show: imr?.legend ?? true, top: 0, type: "scroll", selected: imr?.selected },
    grid: imr ? { left: 80, right: 30, top: 55, bottom: imr.navigator ? 85 : 45 }
      : { left: 64, right: 24, top: 45, bottom: 60 },
    xAxis: { type: "category", data: chart.points.map((p, index) => imr ? index + (chart.code === "movingRange" ? 2 : 1) : p.label),
      boundaryGap: false, name: imr?.xLabel, nameLocation: "middle", nameGap: 28 },
    yAxis: { type: "value", scale: true, name: imr?.yLabel, nameLocation: "middle", nameGap: 65,
      ...(imr ? { axisLabel: { formatter: (v: number) => formatControlChartNumber(v, imr.locale) } } : {}) },
    dataZoom: [{ type: "inside", filterMode: "none" }, ...(!imr || imr.navigator ? [{ type: "slider" as const, bottom: 5, height: 20, filterMode: "none" as const }] : [])],
    series: [
      line(labels.value, chart.points.map((p) => p.value), theme.categorical[0]),
      line(labels.center, chart.points.map((p) => p.center), theme.categorical[2] ?? theme.categorical[0], true),
      ...(chart.points.some((p) => p.lower != null) ? [
        line(labels.lower, chart.points.map((p) => p.lower), theme.fgSecondary, true),
        line(labels.upper, chart.points.map((p) => p.upper), theme.fgSecondary, true),
      ] : []),
      ...([["lsl", imr?.lsl, imr?.lslLabel], ["usl", imr?.usl, imr?.uslLabel]] as const).flatMap(([, value, label]) => {
        if (value == null || !label || chart.code !== "individuals") return [];
        return [{ ...line(label, chart.points.map(() => value), theme.categorical[4] ?? theme.accent, true),
          lineStyle: { color: theme.categorical[4] ?? theme.accent, type: "dotted" as const, width: 2 } }];
      }),
      { type: "scatter", name: labels.signal, symbolSize: 10, itemStyle: { color: theme.categorical[3] ?? theme.accent },
        data: chart.points.map((p, index) => (imr ? imr.signalIndices.has(index) : p.beyondLimits) ? p.value : null), z: 5, clip: true },
    ],
  };
}
