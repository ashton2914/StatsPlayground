import type { EChartsOption, LineSeriesOption, ScatterSeriesOption, SeriesOption } from "echarts";
import { MSA_DIAGNOSTIC_DEFAULTS, type MsaChartLimits, type MsaChartSubgroup, type MsaDiagnosticDisplayOptions, type MsaResponse, type MsaTypeIReport } from "@/types/msa";
import type { MsaEmpComparison, MsaEmpComparisonDisplay, MsaLinearityDisplay, MsaLinearityReport } from "@/types/msaEmp";

type Label = (key: string) => string;

export function comparisonOption(report: MsaEmpComparison, display: MsaEmpComparisonDisplay = {}, label: Label): EChartsOption {
  const first = report.groups[0];
  if (!first || report.center == null || report.unavailableReason) return {};
  const center = report.center;
  const extent = report.groups.map((group) => group.value);
  if (display.centerLine !== false) extent.push(center);
  if (display.limits !== false) extent.push(first.lower, first.upper);
  const minimum = Math.min(...extent), maximum = Math.max(...extent);
  const padding = (maximum - minimum) * 0.05;
  const lines = [
    ...(display.centerLine !== false ? [{yAxis:center,name:label("centerLine")}] : []),
    ...(display.limits !== false ? [
      {yAxis:first.lower,name:label("lower")}, {yAxis:first.upper,name:label("upper")},
    ] : []),
    ...(display.style === "needles" ? report.groups.map((group, index) => [
      {coord:[index,center],lineStyle:{type:"solid" as const}},
      {coord:[index,group.value],label:{show:false}},
    ] as [{coord:number[];lineStyle:{type:"solid"}},{coord:number[];label:{show:false}}]) : []),
  ];
  return {
    ...base(), xAxis:{type:"category",data:report.groups.map((group) => group.level),axisLabel:{hideOverlap:true}},
    yAxis:{...valueY(label("value")),scale:true,
      min:minimum < maximum ? (Number.isFinite(minimum - padding) ? minimum - padding : minimum) : undefined,
      max:minimum < maximum ? (Number.isFinite(maximum + padding) ? maximum + padding : maximum) : undefined,
    },
    series:[{
      type:display.style === "connected" ? "line" : "scatter",
      data:report.groups.map((group) => group.value),symbolSize:8,
      markLine:lines.length ? {symbol:"none",silent:true,label:{formatter:"{b}",position:"insideEndTop"},data:lines} : undefined,
      markArea:display.limits !== false && display.shading ? {
        silent:true,itemStyle:{opacity:0.08},data:[[{yAxis:first.lower},{yAxis:first.upper}]],
      } : undefined,
    }],
  };
}

const valueY = (name?: string) => ({
  type: "value" as const, scale: true, name,
  nameLocation: "middle" as const, nameRotate: 90, nameGap: 42,
});
const valueX = (name?: string) => ({
  type: "value" as const, name, nameLocation: "middle" as const, nameGap: 28,
});

const base = (): EChartsOption => ({
  animation: false, backgroundColor: "transparent",
  tooltip: { trigger: "item", confine: true },
  legend: { type: "scroll", top: 0, selectedMode: false },
  grid: { left: 42, right: 24, top: 52, bottom: 30, containLabel: true },
  xAxis: valueX(),
  yAxis: valueY(),
});

function referenceLines(limits: MsaChartLimits | null, label: Label, center?: number | null) {
  if (!limits) return center == null ? undefined : {
    symbol: "none", silent: true, data: [{ yAxis: center, label: { formatter: label("center"), position: "insideEndTop" as const } }],
  };
  return {
    symbol: "none", silent: true, label: { position: "insideEndTop" as const },
    data: [
      { yAxis: limits.center, name: label("center"), label: { formatter: label("center") } },
      { yAxis: limits.lower, name: label("lcl"), label: { formatter: label("lcl") }, lineStyle: { type: "dashed" as const } },
      { yAxis: limits.upper, name: label("ucl"), label: { formatter: label("ucl") }, lineStyle: { type: "dashed" as const } },
    ],
  };
}

export function gaugePatternOption(groups: MsaChartSubgroup[], nested: boolean, means: boolean, interaction: boolean, label: Label): EChartsOption {
  const parts = [...new Map(groups.map((g) => [g.partId, nested ? `${g.operator}\n${g.part}` : g.part])).entries()];
  const series = [...new Set(groups.map((g) => g.seriesId))].map((id): SeriesOption => {
    const cells = groups.filter((g) => g.seriesId === id);
    return {
      id, name: cells[0].operator, type: means && interaction ? "line" : "scatter",
      connectNulls: false, symbolSize: means ? 8 : 5,
      data: means ? parts.map(([partId], x) => {
        const g = cells.find((g) => g.partId === partId);
        return { name: g ? `${g.operator} / ${g.part} (n=${g.count})` : "", value: [x, g?.mean ?? null] };
      }) : cells.flatMap((g) => g.observations.map((p) => ({
        name: `${label("row")} ${p.rowId} · ${g.operator} / ${g.part}`,
        value: [parts.findIndex(([id]) => id === g.partId), p.value],
      }))),
    };
  });
  return { ...base(), xAxis: { type: "category", data: parts.map(([, text]) => text), axisLabel: { hideOverlap: true, width: 100, overflow: "truncate" } },
    yAxis: valueY(label(means ? "mean" : "measurement")), series };
}

export function subgroupOption(groups: MsaChartSubgroup[], key: "mean" | "range" | "standardDeviation", limits: MsaChartLimits | null, label: Label, center?: number | null, display?: MsaDiagnosticDisplayOptions): EChartsOption {
  const ids = [...new Set(groups.map((g) => g.seriesId))];
  const options = { ...MSA_DIAGNOSTIC_DEFAULTS, ...display };
  const centerValue = limits?.center ?? center;
  const lines = [
    ...(options.centerLine && centerValue != null ? [{ yAxis:centerValue, name:label("center"), label:{formatter:label("center")} }] : []),
    ...(options.limits && limits ? [
      { yAxis:limits.lower, name:label("lcl"), label:{formatter:label("lcl")}, lineStyle:{type:"dashed" as const} },
      { yAxis:limits.upper, name:label("ucl"), label:{formatter:label("ucl")}, lineStyle:{type:"dashed" as const} },
    ] : []),
    ...(options.separators ? groups.flatMap((group, index) =>
      index > 0 && group.seriesId !== groups[index - 1].seriesId
        ? [{ xAxis:index - 0.5, label:{show:false}, lineStyle:{type:"dotted" as const} }] : []
    ) : []),
  ];
  return { ...base(), xAxis: { type: "category", data: groups.map((g) => `${g.operator}\n${g.part}${g.third === null ? "" : `\n${g.third}`}`),
    axisLabel: { hideOverlap: true, width: 100, overflow: "truncate" } },
    yAxis: { ...valueY(label(key)), scale: key === "mean", min: key === "mean" ? undefined : 0 },
    series: [...ids.map((id, i): SeriesOption => ({
      id, name: groups.find((g) => g.seriesId === id)!.operator, type: options.connectPoints ? "line" : "scatter", connectNulls: false,
      data: groups.map((g) => g.seriesId === id ? g[key] : null),
      markLine: i === 0 && lines.length ? {
        symbol:"none",silent:true,label:{show:options.limitLabels,position:"insideEndTop"},data:lines,
      } : undefined,
      markArea: i === 0 && options.shading && options.limits && limits ? {
        silent:true,itemStyle:{opacity:0.08},data:[[{yAxis:limits.lower},{yAxis:limits.upper}]],
      } : undefined,
    })), ...(key === "mean" && options.rawObservations ? [{
      id:"raw-observations",name:label("observations"),type:"scatter" as const,symbolSize:4,
      data:groups.flatMap((group, index) => group.observations.map((point) => ({
        name:`${label("row")} ${point.rowId} · ${group.operator} / ${group.part}`,
        value:[index,point.value],
      }))),
    }] : [])],
  };
}

export function operatorMeansOption(means: NonNullable<NonNullable<MsaResponse["charts"]>["gauge"]>["operatorMeans"], label: Label): EChartsOption {
  return { ...base(), xAxis: { type: "category", data: means.map((m) => m.operator) },
    yAxis: valueY(label("mean")),
    series: [{ type: "scatter", name: label("mean"), symbolSize: 9,
      data: means.map((m, i) => ({ name: `${m.operator} (n=${m.count})`, value: [i, m.mean] })) }] };
}

export function componentOption(result: MsaResponse, percentage: "contributionPercent" | "studyPercent", label: Label): EChartsOption {
  const components = result.components.filter((c) => ["repeatability", "reproducibility", "partVariation"].includes(c.source));
  return { ...base(), xAxis: { type: "category", data: components.map((c) => label(c.source)), axisLabel: { width: 100, overflow: "break" } },
    yAxis: { ...valueY(label(percentage)), scale: false, min: 0 },
    series: [{ type: "bar", name: label(percentage), data: components.map((c) => c[percentage]) }] };
}

export function agreementOption(result: MsaResponse, label: Label, comparisonLabel = (a: MsaResponse["agreements"][number]) => label(a.comparison)): EChartsOption {
  const agreements = result.agreements;
  const y = agreements.map(comparisonLabel);
  return { ...base(), grid: { left: 12, right: 22, top: 52, bottom: 38, containLabel: true },
    xAxis: { ...valueX(label("agreement")), min: 0, max: 1 },
    yAxis: { type: "category", data: y, axisLabel: { width: 160, overflow: "truncate" } },
    series: [
      { type: "scatter", name: label("agreement"), symbolSize: 9, data: agreements.map((a, i) => ({ name: y[i], value: [a.agreement, i] })) },
      { type: "custom", name: label("confidenceInterval"), clip: true,
        data: agreements.map((a, i) => [a.lower, i, a.upper]),
        renderItem: (params, api) => {
          const a = agreements[params.dataIndex];
          const start = api.coord([a.lower, params.dataIndex]);
          const end = api.coord([a.upper, params.dataIndex]);
          return { type: "line", shape: { x1: start[0], y1: start[1], x2: end[0], y2: end[1] }, style: { stroke: api.visual("color") as string, lineWidth: 2 } };
        } },
    ] };
}

export function confusionOption(result: MsaResponse, operator: string, label: Label): EChartsOption {
  const cells = result.charts?.confusion.filter((c) => c.operator === operator) ?? [];
  const references = [...new Set(cells.map((c) => c.reference))];
  const ratings = [...new Set(cells.map((c) => c.rating))];
  return { ...base(), xAxis: { ...valueX(label("rating")), type: "category", data: ratings },
    yAxis: { ...valueY(label("reference")), type: "category", data: references },
    series: [{ type: "scatter", name: label("count"), symbol: "rect", symbolSize: 36,
      label: { show: true, formatter: (p) => String((p.value as number[])[2]) },
      data: cells.map((c) => ({ name: `${c.reference} → ${c.rating}`, value: [ratings.indexOf(c.rating), references.indexOf(c.reference), c.count] })) }] };
}

export function biasOption(result: MsaResponse, label: Label): EChartsOption {
  return linearityOption({ points: result.points, overallBias: null, averageBias: [] }, {}, label);
}

export function linearityOption(
  report: Pick<MsaLinearityReport, "points" | "overallBias" | "averageBias">,
  display: MsaLinearityDisplay = {}, label: Label,
): EChartsOption {
  const points = report.points.filter((p) => p.group !== "residuals");
  const sorted = points.slice().sort((a, b) => a.x - b.x);
  const series: (LineSeriesOption | ScatterSeriesOption)[] = [];
  if (display.rawObservations !== false) series.push({
    type: "scatter", name: label("observations"),
    data: points.map((p) => ({ name: `${label("row")} ${p.rowId}`, value: [p.x, p.y] })), symbolSize: 6,
  });
  for (const key of ["fitted", "lower", "upper"] as const) {
    if (key === "fitted" ? display.fit !== false : display.confidenceCurves !== false) series.push({
        type: "line", name: label(key === "fitted" ? "regression" : "confidenceInterval"), symbol: "none", connectNulls: false,
        lineStyle: { type: key === "fitted" ? "solid" : "dashed" },
        data: sorted.map((p) => [p.x, p[key]]),
    });
  }
  if (display.averageBias !== false && report.averageBias.length) series.push({
    type:"scatter",name:label("averageBias"),symbol:"diamond",symbolSize:10,
    data:report.averageBias.map((point)=>[point.reference,point.bias]),
  });
  if (display.overallMeanBias && report.overallBias && sorted.length) series.push({
    type:"line",name:label("overallMeanBias"),symbol:"none",lineStyle:{type:"dotted"},
    data:[[sorted[0].x,report.overallBias.bias],[sorted[sorted.length-1].x,report.overallBias.bias]],
  });
  if (series[0]) series[0].markLine = {
    symbol:"none",silent:true,data:[{yAxis:0,label:{formatter:label("zeroBias"),position:"insideEndTop"}}],
  };
  return { ...base(), xAxis: valueX(label("reference")), yAxis: valueY(label("bias")), series };
}

export function stabilityOption(points: MsaResponse["points"], limits: MsaChartLimits | null, descriptive: boolean, label: Label): EChartsOption {
  return { ...base(), xAxis: valueX(label("order")),
    series: [{ type: descriptive ? "scatter" : "line", name: label("observations"), connectNulls: false,
      data: points.map((p) => ({ name: `${label("row")} ${p.rowId}`, value: [p.x, p.y] })), markLine: referenceLines(limits, label) }] };
}

export function typeISequenceOption(result: MsaResponse, label: Label): EChartsOption {
  const report = result.typeI;
  return {
    ...base(), xAxis:valueX(label("observation")), yAxis:valueY(label("measurement")),
    tooltip:{trigger:"axis",confine:true,renderMode:"richText"},
    series:[
      {type:"line",name:label("measurement"),data:result.points.map((p)=>({name:p.rowId,value:[p.x,p.y]})),symbolSize:6},
      ...(["reference","mean"] as const).map((key):LineSeriesOption=>({
        type:"line",name:label(key),symbol:"none",
        data:result.points.map((p)=>[p.x,report?.[key] ?? null]),
        lineStyle:{type:key === "mean" ? "dashed" : "dotted"},
      })),
    ],
  };
}

export function typeIQqOption(report: MsaTypeIReport, label: Label): EChartsOption {
  return {...base(),xAxis:valueX(label("quantile")),yAxis:valueY(label("measurement")),
    tooltip:{trigger:"item",confine:true,renderMode:"richText"},
    series:[
      {type:"scatter",name:label("measurement"),data:report.qq.map((p)=>({name:p.rowId,value:[p.quantile,p.value]}))},
      {type:"line",name:label("normalReference"),symbol:"none",
        data:report.qq.map((p)=>[p.quantile,report.mean + p.quantile*report.standardDeviation])},
    ]};
}

export function histogramOption(result: MsaResponse, label: Label): EChartsOption {
  const histogram = result.charts!.histogram!;
  return { ...base(), xAxis: { ...valueX(label("measurement")), scale: true,
      min: Math.min(histogram.bins[0].lower, histogram.reference), max: Math.max(histogram.bins[histogram.bins.length - 1].upper, histogram.reference) },
    yAxis: { ...valueY(label("count")), min: 0, minInterval: 1 },
    series: [{ type: "custom", name: label("count"), clip: true,
      data: histogram.bins.map((b) => [b.lower, b.count, b.upper]),
      renderItem: (params, api) => {
        const bin = histogram.bins[params.dataIndex];
        const start = api.coord([bin.lower, 0]);
        const end = api.coord([bin.upper, bin.count]);
        return { type: "rect", shape: { x: start[0], y: end[1], width: Math.max(1, end[0] - start[0] - 1), height: Math.max(0, start[1] - end[1]) },
          style: { fill: api.visual("color") as string } };
      },
      markLine: { symbol: "none", silent: true, data: [
        { xAxis: histogram.reference, label: { formatter: label("reference"), position: "insideEndTop", rotate: 0, align: "left" } },
        { xAxis: histogram.mean, label: { formatter: label("mean"), position: "insideStartTop", rotate: 0, align: "left" }, lineStyle: { type: "dashed" } },
      ] },
    }] };
}
