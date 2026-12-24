import type { EChartsOption } from "echarts";

import { getGraphTheme } from "@/graphCore/theme";
import type { OcCurveDefinition, OcCurvePoint, OcCurveResult, OcProbability } from "@/types/ocCurve";

export function ocPlanColor(id: string): string {
  const colors = getGraphTheme().categorical;
  let hash = 0;
  for (const character of id) hash = (Math.imul(hash, 31) + character.codePointAt(0)!) >>> 0;
  return colors[hash % colors.length];
}

export function ocPlanColors(plans: readonly { id: string }[], previous: ReadonlyMap<string, string> = new Map()): Map<string, string> {
  const palette = getGraphTheme().categorical, colors = new Map<string, string>(), used = new Set<string>();
  for (const plan of plans) {
    const color = previous.get(plan.id);
    if (color && palette.includes(color) && !used.has(color)) {
      colors.set(plan.id, color); used.add(color);
    }
  }
  for (const plan of [...plans].sort((a, b) => a.id < b.id ? -1 : a.id > b.id ? 1 : 0)) {
    if (colors.has(plan.id)) continue;
    const start = palette.indexOf(ocPlanColor(plan.id));
    const color = palette.map((_, offset) => palette[(start + offset) % palette.length]).find((value) => !used.has(value));
    if (!color) throw new Error("OC plan count exceeds the shared chart palette");
    colors.set(plan.id, color); used.add(color);
  }
  return colors;
}

export function formatOcProbability(p: OcProbability, locale: string, underflow: string): string {
  if (p.underflowed) return `${underflow} (log(P) = ${new Intl.NumberFormat(locale, {
    maximumFractionDigits: 7,
  }).format(p.logValue!)})`;
  return new Intl.NumberFormat(locale, { style: "percent", maximumSignificantDigits: 8,
    notation: p.value > 0 && p.value < 0.000001 ? "scientific" : "standard" }).format(p.value);
}

export function formatOcQuality(point: OcCurvePoint, definition: OcCurveDefinition, locale: string): string {
  const percent = new Intl.NumberFormat(locale, { style: "percent", maximumSignificantDigits: 8 })
    .format(point.fractionNonconforming);
  return definition.model.type === "binomial" ? percent
    : `${new Intl.NumberFormat(locale).format(point.lotNonconforming!)} / ${new Intl.NumberFormat(locale).format(definition.model.lotSize)} (${percent})`;
}

export function ocCurveOption(result: OcCurveResult, definition: OcCurveDefinition, labels: {
  x: string; y: string; underflow: string;
}, locale: string, planColors: ReadonlyMap<string, string> = ocPlanColors(definition.plans)): EChartsOption {
  const names = new Map(definition.plans.map((p) => [p.id, p.name]));
  const displayName = (id: string) => {
    const name = names.get(id) ?? id;
    return definition.plans.filter((plan) => plan.name === name).length > 1 ? `${name} (${id})` : name;
  };
  return {
    animation: false, legend: { top: 0, type: "scroll", formatter: displayName },
    grid: { left: 12, right: 12, top: 50, bottom: 60, containLabel: true },
    xAxis: { type: "value", name: labels.x, nameLocation: "middle", nameGap: 32,
      min: definition.plotRange.lowerPercent, max: definition.plotRange.upperPercent,
      axisLabel: { formatter: "{value}%" } },
    yAxis: { type: "value", name: labels.y, nameTextStyle: { align: "left" }, min: 0, max: 100,
      axisLabel: { formatter: "{value}%" } },
    tooltip: { trigger: "item", renderMode: "richText", confine: true, formatter: (params) => {
      if (Array.isArray(params)) return "";
      const plan = result.plans.find((p) => p.planId === params.seriesId);
      const point = plan?.curve[params.dataIndex];
      return !plan || !point ? "" : `${displayName(plan.planId)}\n${labels.x}: ${formatOcQuality(point, definition, locale)}\n${labels.y}: ${formatOcProbability(point.acceptance, locale, labels.underflow)}`;
    } },
    series: result.plans.map((plan) => ({
      id: plan.planId, name: plan.planId, type: "line", clip: true, smooth: false,
      step: definition.model.type === "hypergeometric" ? "end" : false,
      showSymbol: definition.model.type === "hypergeometric", symbolSize: 5,
      itemStyle: { color: planColors.get(plan.planId) }, lineStyle: { color: planColors.get(plan.planId), width: 2 },
      data: plan.curve.map((point) => [point.fractionNonconforming * 100, point.acceptance.value * 100]),
    })),
  };
}
