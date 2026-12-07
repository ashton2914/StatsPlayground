import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { EChartsOption } from "echarts";

import { AnalysisButton, AnalysisFrame, AnalysisGraph, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import type { AnalysisExecutionState } from "@/components/analysis/useAnalysisExecution";
import { msaCategory, type MsaResponse } from "@/types/msa";
import { MsaChart } from "./MsaChart";

function plotOption(result: MsaResponse, group: string, color: string, text: string, border: string): EChartsOption {
  const points = result.points.filter((p) => group === "all" ? p.group !== "residuals" : p.group === group).slice().sort((a,b) => a.x-b.x);
  const series: NonNullable<EChartsOption["series"]> = [{
    type: result.study === "linearityBias" || result.components.length > 0 ? "scatter" : "line", name: group,
    data: points.map((p) => [p.x,p.y]), symbolSize: 5, connectNulls: false,
    lineStyle: { color }, itemStyle: { color },
  }];
  for (const key of ["fitted","lower","upper"] as const) {
    if (points.some((p) => p[key] != null)) series.push({
      type: "line", data: points.map((p) => [p.x,p[key]]), symbol: "none",
      lineStyle: { color: key === "fitted" ? text : border, type: key === "fitted" ? "solid" : "dashed" },
    });
  }
  return {
    animation: false, backgroundColor: "transparent", textStyle: { color: text },
    tooltip: { trigger: "axis" }, grid: { left: 64, right: 28, top: 28, bottom: 45 },
    xAxis: { type: "value", axisLabel: { color: text }, splitLine: { lineStyle: { color: border } } },
    yAxis: { type: "value", scale: true, axisLabel: { color: text }, splitLine: { lineStyle: { color: border } } },
    series,
  };
}

export function MsaAnalysisReport({ state, datasetMissing }: { state: AnalysisExecutionState; datasetMissing: boolean }) {
  const { t, i18n } = useTranslation();
  const [showExclusions, setShowExclusions] = useState(false);
  if (datasetMissing) return <AnalysisText role="alert">{t("workspace.analysisSourceMissing")}</AnalysisText>;
  if (state.status === "error") {
    const key = ["rangeRequiresBalancedCrossed", "rangeConstantsUnsupported"].find((code) => state.error.includes(`msa.${code}`));
    return <AnalysisText role="alert">{key ? t(`msa.${key}`) : state.error}</AnalysisText>;
  }
  if (state.status !== "success" || state.analysisKind !== "msa") return <AnalysisText role="status">{t("msa.running")}</AnalysisText>;
  const result = state.result;
  const format = (v: number | null) => v == null ? "—" : new Intl.NumberFormat(i18n.language, { maximumSignificantDigits: 6 }).format(v);
  const label = (code: string) => {
    const [base,...suffix] = code.split(":");
    return `${t(`msa.metrics.${base}`, { defaultValue: base })}${suffix.length ? ` (${suffix.join(":")})` : ""}`;
  };
  const style = typeof document === "undefined" ? null : getComputedStyle(document.documentElement);
  const text = style?.getPropertyValue("--fg-primary").trim() || "#5a5a5a";
  const border = style?.getPropertyValue("--border-main").trim() || "#a0a0a0";
  const accent = style?.getPropertyValue("--fg-accent").trim() || "#237b9a";
  const groups = result.study === "stability" ? ["individuals","movingRange"] : result.points.some((p) => p.group === "residuals") ? ["all","residuals"] : ["all"];
  return (
    <AnalysisStack data-msa-report>
      <AnalysisFrame title={t("msa.method")}>
        <AnalysisText>{t(`msa.categories.${msaCategory(result.study)}`)} · {t(result.estimator === "averageRange" ? "msa.averageRange" : `msa.estimators.${result.estimator}`, { defaultValue: result.estimator })} · {t("msa.observations")}: {result.observations}</AnalysisText>
        {result.model && <AnalysisText>{t("msa.modelLabel")}: {t(`msa.models.${result.model}`)}</AnalysisText>}
        {result.convergenceScore != null && <AnalysisText>{t("msa.iterations")}: {result.iterations} · {t("msa.convergence")}: {format(result.convergenceScore)}</AnalysisText>}
        {result.warnings.map((code) => <AnalysisText key={code} role="status">{t(code === "averageRangeConvention" ? "msa.averageRangeConvention" : `msa.warnings.${code}`)}</AnalysisText>)}
      </AnalysisFrame>
      <AnalysisTable title={t("msa.summary")} columns={[
        { key: "metric", label: t("msa.metric"), rowHeader: true }, { key: "value", label: t("msa.value"), numeric: true },
      ]} rows={result.metrics.map((m) => ({ key: m.code, cells: [label(m.code), <span title={m.unavailableReason ? t("msa.unavailable") : undefined}>{format(m.value)}</span>] }))} />
      {result.components.length > 0 && <AnalysisTable title={t("msa.components")} width="wide"
        columns={["source","variance","standardDeviation","studyVariation","contributionPercent","studyPercent","tolerancePercent","boundary"].map((key) => ({ key, label: t(`msa.columns.${key}`), numeric: key !== "source" && key !== "boundary", rowHeader: key === "source" }))}
        rows={result.components.map((c) => ({ key: c.source, cells: [
          t(`msa.sources.${c.source}`, { defaultValue: c.source }),format(c.variance),format(c.standardDeviation),format(c.studyVariation),
          format(c.contributionPercent),format(c.studyPercent),format(c.tolerancePercent), c.boundary ? t("msa.yes") : "—",
        ] }))} />}
      {result.agreements.length > 0 && <AnalysisTable title={t("msa.agreement")} width="wide"
        columns={["comparison","inspected","matched","agreement","lower","upper","kappa"].map((key) => ({ key, label: t(`msa.columns.${key}`), numeric: key !== "comparison", rowHeader: key === "comparison" }))}
        rows={result.agreements.map((a) => ({ key: a.comparison, cells: [
          label(a.comparison),a.inspected,a.matched,format(a.agreement),format(a.lower),format(a.upper),format(a.kappa),
        ] }))} />}
      {result.dispersion && <>
        <AnalysisGraph title={t(`msa.dispersion.${result.dispersion.chartType}Chart`)} graphRole="msa-dispersion"
          strategy={{ mode: "custom", render: () => <MsaChart title={t(`msa.dispersion.${result.dispersion!.chartType}Chart`)} option={{
            animation: false, textStyle: { color: text },
            tooltip: { trigger: "axis" }, grid: { left: 64, right: 28, top: 40, bottom: 100 },
            xAxis: { type: "category", data: result.dispersion!.subgroups.map((g) => [g.operator, g.part, g.third].filter((v) => v !== null).join(" / ")),
              axisLabel: { color: text, rotate: 35, hideOverlap: true } },
            yAxis: { type: "value", min: 0, name: t(`msa.dispersion.${result.dispersion!.chartType}`),
              axisLabel: { color: text }, splitLine: { lineStyle: { color: border } } },
            series: [{ type: "line", connectNulls: false, data: result.dispersion!.subgroups.map((g) => g.value),
              lineStyle: { color: accent }, itemStyle: { color: accent },
              markLine: result.dispersion!.average == null ? undefined : {
                silent: true, symbol: "none", lineStyle: { color: text, type: "dashed" },
                label: { formatter: t("msa.dispersion.average"), color: text, position: "insideEndTop" },
                data: [{ yAxis: result.dispersion!.average }],
              } }],
          }} /> }} />
        <AnalysisTable title={t("msa.dispersion.subgroups")} width="wide"
          columns={[
            { key: "operator", label: t("msa.roles.operator"), rowHeader: true },
            { key: "part", label: t("msa.roles.part") },
            ...(result.study === "expanded" ? [{ key: "third", label: t("msa.roles.third") }] : []),
            { key: "count", label: t("msa.observations"), numeric: true },
            { key: "value", label: t(`msa.dispersion.${result.dispersion.chartType}`), numeric: true },
            { key: "reason", label: t("msa.reason") },
          ]}
          rows={result.dispersion.subgroups.map((g, index) => ({ key: String(index), cells: [
            g.operator, g.part, ...(result.study === "expanded" ? [g.third ?? "—"] : []),
            g.count, format(g.value), g.unavailableReason ? t(`msa.dispersion.${g.unavailableReason}`) : "—",
          ] }))} />
        <AnalysisText>{t("msa.dispersion.scope")}</AnalysisText>
      </>}
      {groups.map((group) => result.points.length > 0 && <AnalysisGraph key={group} title={t(`msa.plots.${group}`)} graphRole={`msa-${group}`} strategy={{ mode: "custom", render: () => <MsaChart title={t(`msa.plots.${group}`)} option={plotOption(result,group,accent,text,border)} /> }} />)}
      {result.components.length > 0 && <AnalysisGraph title={t("msa.components")} graphRole="msa-variation" strategy={{ mode:"custom",render:()=><MsaChart title={t("msa.components")} option={{
        animation:false,textStyle:{color:text},grid:{left:60,right:25,top:25,bottom:65},tooltip:{trigger:"axis"},
        xAxis:{type:"category",data:["repeatability","reproducibility","partVariation"].map((key)=>t(`msa.sources.${key}`)),axisLabel:{color:text}},
        yAxis:{type:"value",name:t("msa.columns.contributionPercent"),axisLabel:{color:text},splitLine:{lineStyle:{color:border}}},
        series:[{type:"bar",itemStyle:{color:accent},data:["repeatability","reproducibility","partVariation"].map((key)=>result.components.find((c)=>c.source===key)?.contributionPercent ?? null)}],
      }} /> }} />}
      {result.agreements.length > 0 && <AnalysisGraph title={t("msa.agreement")} graphRole="msa-agreement" strategy={{mode:"custom",render:()=><MsaChart title={t("msa.agreement")} option={{
        animation:false,textStyle:{color:text},grid:{left:180,right:30,top:20,bottom:35},tooltip:{trigger:"axis"},
        yAxis:{type:"category",data:result.agreements.map((a)=>label(a.comparison)),axisLabel:{color:text}},
        xAxis:{type:"value",min:0,max:1,axisLabel:{color:text},splitLine:{lineStyle:{color:border}}},
        series:[{type:"bar",itemStyle:{color:accent},data:result.agreements.map((a)=>a.agreement)}],
      }} />}} />}
      <AnalysisFrame title={t("msa.exclusions")}>
        <AnalysisText>{t("msa.excludedCount", { count: result.exclusions.length })}</AnalysisText>
        <AnalysisButton onClick={() => setShowExclusions(!showExclusions)} aria-expanded={showExclusions}>{t("msa.showExclusions")}</AnalysisButton>
        {showExclusions && <AnalysisTable title={t("msa.exclusions")} columns={[{ key: "row", label: t("msa.row") },{ key: "reason", label: t("msa.reason") }]}
          rows={result.exclusions.map((e) => ({ key: e.rowId, cells: [e.rowId,t(`msa.exclusionReasons.${e.reason}`)] }))} />}
      </AnalysisFrame>
    </AnalysisStack>
  );
}
