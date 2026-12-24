import type { EChartsOption } from "echarts";

import { getGraphTheme } from "@/graphCore/theme";
import type { ParetoResponse } from "@/types/pareto";

export function paretoOption(result: ParetoResponse, labels: {
  count: string; cumulative: string; reference: string;
}, locale: string): EChartsOption {
  const theme = getGraphTheme();
  const number = new Intl.NumberFormat(locale, { maximumFractionDigits: 2 });
  return {
    animation: false,
    tooltip: { trigger: "axis", confine: true, valueFormatter: (value) => typeof value === "number" ? number.format(value) : String(value) },
    legend: { top: 0, type: "scroll" },
    grid: { left: 12, right: 12, top: 65, bottom: 85, containLabel: true },
    xAxis: { type: "category", data: result.categories.map((c) => c.category),
      axisLabel: { rotate: 30, width: 110, overflow: "truncate", hideOverlap: true } },
    yAxis: [
      { type: "value", name: labels.count, min: 0, minInterval: 1 },
      { type: "value", name: labels.cumulative, min: 0, max: 100, splitLine: { show: false }, axisLabel: { formatter: "{value}%" } },
    ],
    dataZoom: result.categories.length > 20 ? [
      { type: "inside", xAxisIndex: 0, filterMode: "none", startValue: 0, endValue: 19 },
      { type: "slider", xAxisIndex: 0, bottom: 5, height: 20, filterMode: "none", startValue: 0, endValue: 19 },
    ] : [],
    series: [
      { type: "bar", name: labels.count, clip: true, barMaxWidth: 65,
        data: result.categories.map((c) => ({ value: c.count,
          itemStyle: { color: theme.categorical[c.leadingContributor ? 0 : 8] } })) },
      { type: "line", name: labels.cumulative, yAxisIndex: 1, clip: true, symbolSize: 6,
        itemStyle: { color: theme.categorical[1] }, lineStyle: { color: theme.categorical[1], width: 2 },
        data: result.categories.map((c) => c.cumulativePercent),
        markLine: { silent: true, symbol: "none",
          lineStyle: { color: theme.categorical[8], type: "dashed" },
          label: { formatter: labels.reference, position: "insideEndTop", color: theme.categorical[8] },
          data: [{ yAxis: result.referencePercent }] } },
    ],
  };
}
