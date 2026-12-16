import { format, type EChartsOption, type LineSeriesOption } from "echarts";
import { getGraphTheme } from "@/graphCore/theme";
import type { ControlChartSeries } from "@/types/controlChart";
import { formatControlChartNumber } from "./controlChartDisplay";

interface ImrChartOptions {
  locale: string; legend: boolean; selected: Record<string, boolean>; navigator: boolean;
  xLabel: string; yLabel: string; signalIndices: Set<number>; lsl?: number | null; usl?: number | null;
  lslLabel: string; uslLabel: string;
  observationLabel?: string; sourceLabel?: string; sizeLabel?: string; countLabel?: string;
}

export function controlChartOption(chart: ControlChartSeries, labels: {
  value: string; center: string; lower: string; upper: string; signal: string;
  edgeCenter?: string; edgeLower?: string; edgeUpper?: string;
}, imr?: ImrChartOptions): EChartsOption {
  const theme = getGraphTheme();
  const f = (value: number | null) => formatControlChartNumber(value, imr?.locale ?? "en");
  const escape = (value: string) => format.encodeHTML(value);
  const line = (name: string, data: (number | null)[], color: string, dashed = false, edgeName = name): LineSeriesOption => ({
    type: "line", name, data, showSymbol: !dashed, symbolSize: 5, clip: true,
    lineStyle: { color, type: dashed ? "dashed" : "solid", width: dashed ? 1 : 2 },
    itemStyle: { color }, connectNulls: false, emphasis: { focus: "series" },
    ...(dashed ? { endLabel: { show: true, formatter: (params) => {
      const value = typeof params.value === "number" ? params.value : null;
      return `${edgeName} = ${f(value)}`;
    }, color, fontSize: 11, distance: 6 },
    labelLayout: { moveOverlap: "shiftY" as const, hideOverlap: false } } : {}),
  });
  return {
    animation: false, tooltip: { trigger: "axis", confine: true,
      formatter: (params) => {
        const index = (Array.isArray(params) ? params[0] : params)?.dataIndex;
        const point = index == null ? undefined : chart.points[index];
        if (!point) return "";
        const rows = [
          `${escape(imr?.observationLabel ?? "Observation")}: ${index + (chart.code === "movingRange" ? 2 : 1)}`,
          `${escape(imr?.sourceLabel ?? "Source label")}: ${escape(point.label)}`,
          `${escape(labels.value)}: ${f(point.value)}`,
          `${escape(labels.center)}: ${f(point.center)}`,
          ...(point.lower != null ? [`${escape(labels.lower)}: ${f(point.lower)}`] : []),
          ...(point.upper != null ? [`${escape(labels.upper)}: ${f(point.upper)}`] : []),
          ...(point.sampleSize != null ? [`${escape(imr?.sizeLabel ?? "n")}: ${f(point.sampleSize)}`] : []),
          ...(point.sourceCount != null ? [`${escape(imr?.countLabel ?? "Count")}: ${f(point.sourceCount)}`] : []),
          ...((imr ? imr.signalIndices.has(index) : point.beyondLimits) ? [escape(labels.signal)] : []),
        ];
        return rows.join("<br>");
      } },
    legend: { show: imr?.legend ?? true, top: 0, type: "scroll", selected: imr?.selected },
    grid: imr ? { left: 80, right: 125, top: 55, bottom: imr.navigator ? 85 : 45 }
      : { left: 64, right: 125, top: 45, bottom: 60 },
    xAxis: { type: "category", data: chart.points.map((p, index) => imr ? index + (chart.code === "movingRange" ? 2 : 1) : p.label),
      boundaryGap: false, name: imr?.xLabel, nameLocation: "middle", nameGap: 28 },
    yAxis: { type: "value", scale: true, name: imr?.yLabel, nameLocation: "middle", nameGap: 65,
      ...(imr ? { axisLabel: { formatter: (v: number) => formatControlChartNumber(v, imr.locale) } } : {}) },
    dataZoom: [{ type: "inside", filterMode: "none" }, ...(!imr || imr.navigator ? [{ type: "slider" as const, bottom: 5, height: 20, filterMode: "none" as const }] : [])],
    series: [
      line(labels.value, chart.points.map((p) => p.value), theme.categorical[0]),
      line(labels.center, chart.points.map((p) => p.center), theme.categorical[2] ?? theme.categorical[0], true, labels.edgeCenter),
      ...(chart.points.some((p) => p.lower != null) ? [
        line(labels.lower, chart.points.map((p) => p.lower), theme.fgSecondary, true, labels.edgeLower),
        line(labels.upper, chart.points.map((p) => p.upper), theme.fgSecondary, true, labels.edgeUpper),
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
