import type { EChartsOption, LineSeriesOption } from "echarts";
import { getGraphTheme } from "@/graphCore/theme";
import type { ControlChartSeries } from "@/types/controlChart";

export function controlChartOption(chart: ControlChartSeries, labels: { value: string; center: string; lower: string; upper: string; signal: string }): EChartsOption {
  const theme = getGraphTheme();
  const line = (name: string, data: (number | null)[], color: string, dashed = false): LineSeriesOption => ({
    type: "line", name, data, showSymbol: !dashed, symbolSize: 5, clip: true,
    lineStyle: { color, type: dashed ? "dashed" : "solid", width: dashed ? 1 : 2 },
    itemStyle: { color }, connectNulls: false, emphasis: { focus: "series" },
  });
  return {
    animation: false, tooltip: { trigger: "axis", confine: true }, legend: { top: 0, type: "scroll" },
    grid: { left: 64, right: 24, top: 45, bottom: 60 },
    xAxis: { type: "category", data: chart.points.map((p) => p.label), boundaryGap: false },
    yAxis: { type: "value", scale: true },
    dataZoom: [{ type: "inside", filterMode: "none" }, { type: "slider", bottom: 5, height: 20, filterMode: "none" }],
    series: [
      line(labels.value, chart.points.map((p) => p.value), theme.categorical[0]),
      line(labels.center, chart.points.map((p) => p.center), theme.categorical[2] ?? theme.categorical[0], true),
      ...(chart.points.some((p) => p.lower != null) ? [
        line(labels.lower, chart.points.map((p) => p.lower), theme.fgSecondary, true),
        line(labels.upper, chart.points.map((p) => p.upper), theme.fgSecondary, true),
      ] : []),
      { type: "scatter", name: labels.signal, symbolSize: 10, itemStyle: { color: theme.categorical[3] ?? theme.accent },
        data: chart.points.map((p) => p.beyondLimits ? p.value : null), z: 5, clip: true },
    ],
  };
}
