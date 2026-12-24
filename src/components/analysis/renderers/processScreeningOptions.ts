import type { EChartsOption } from "echarts";

import { getGraphTheme } from "@/graphCore/theme";
import type { ProcessScreeningResponse } from "@/types/processScreening";

export function processScreeningOption(result: ProcessScreeningResponse, label: string, locale: string): EChartsOption {
  const ranked = result.characteristics.filter((c) => c.rank !== null);
  const number = new Intl.NumberFormat(locale, { maximumFractionDigits: 2 });
  return {
    animation: false,
    tooltip: { trigger: "axis", confine: true,
      valueFormatter: (value) => typeof value === "number" ? `${number.format(value)}%` : String(value) },
    grid: { left: 12, right: 12, top: 45, bottom: 85, containLabel: true },
    xAxis: { type: "category", data: ranked.map((c) => c.field.name),
      axisLabel: { rotate: 30, width: 110, overflow: "truncate", hideOverlap: true } },
    yAxis: { type: "value", name: label, min: 0, max: 100,
      nameTextStyle: { align: "left" }, nameTruncate: { maxWidth: 220 },
      axisLabel: { formatter: "{value}%" } },
    dataZoom: ranked.length > 20 ? [
      { type: "inside", xAxisIndex: 0, filterMode: "none", startValue: 0, endValue: 19 },
      { type: "slider", xAxisIndex: 0, bottom: 5, height: 20, filterMode: "none", startValue: 0, endValue: 19 },
    ] : [],
    series: [{ type: "bar", name: label, clip: true, barMaxWidth: 65,
      itemStyle: { color: getGraphTheme().categorical[0] },
      data: ranked.map((c) => c.signalPercent) }],
  };
}
