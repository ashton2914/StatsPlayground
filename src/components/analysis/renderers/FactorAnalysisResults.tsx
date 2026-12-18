import { useMemo, useState } from "react";
import type { EChartsOption } from "echarts";
import { useTranslation } from "react-i18next";
import { describeAnalysisDocument } from "@/components/analysis/analysisEditorRegistry";
import type { AnalysisKindViewProps } from "@/components/analysis/analysisViewRegistry";
import { AnalysisButton, AnalysisFrame, AnalysisGraph, AnalysisMethods, AnalysisShell, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import { useAnalysisExecution } from "@/components/analysis/useAnalysisExecution";
import { MultivariateChart } from "@/components/multivariate/MultivariateChart";
import { MultivariateRowTable } from "@/components/multivariate/MultivariateRowTable";
import { Select } from "@/components/ui";
import { factorAnalysisService } from "@/services/factorAnalysisService";
import type { FactorAnalysisResult } from "@/types/factorAnalysis";

const factor = (i: number) => `F${i+1}`;

function FactorPlots({ result: r, names }: { result: FactorAnalysisResult; names: string[] }) {
  const { t } = useTranslation();
  const [axes,setAxes] = useState([0,1]);
  const [x,y] = axes;
  const graph = (key: string, options: EChartsOption) => {
    const title = t(`multivariate.factor.${key}`);
    const option: EChartsOption = { grid: { left: 18, right: 48, bottom: 32, top: 40, containLabel: true },
      tooltip: { trigger: "item" }, ...options };
    return <AnalysisGraph title={title} graphRole={`factor-${key}`} strategy={{ mode: "custom",
      render: () => <MultivariateChart title={title} option={option} /> }} />;
  };
  const plot = (key: string, labels: string[], values: number[][]) => graph(key, r.ss.length === 1 ? {
    xAxis: { type: "category", data: labels }, yAxis: { type: "value", name: factor(0) },
    series: [{ type: "bar", data: values.map(row => row[0]) }],
  } : {
    xAxis: { type: "value", name: factor(x) }, yAxis: { type: "value", name: factor(y) },
    series: [{ type: "scatter", data: values.map((row,i) => ({ name: labels[i], value: [row[x],row[y]] })),
      label: { show: key === "loadingPlot", formatter: "{b}", position: "top" }, labelLayout: { hideOverlap: true } }],
  });
  return <AnalysisStack>
    {graph("scree", { xAxis: { type: "category", data: r.eigenvalues.map((_,i) => String(i+1)) },
      yAxis: { type: "value", min: 0 }, series: [{ type: "line", data: r.eigenvalues, markLine: { data: [{ yAxis: 1 }] } }] })}
    <AnalysisText>{t("multivariate.factor.guidance")}</AnalysisText>
    {r.ss.length > 2 && axes.map((axis,i) => <Select key={i} label={i === 0 ? "X" : "Y"} value={axis}
      onChange={e => setAxes(axes.map((a,j) => i === j ? Number(e.target.value) : a))}>
      {r.ss.map((_,j) => <option key={j} value={j} disabled={axes[1-i] === j}>{factor(j)}</option>)}
    </Select>)}
    {plot("loadingPlot",names,r.loadings)}
    {plot("scorePlot",r.rowIds,r.scores)}
  </AnalysisStack>;
}

export function FactorAnalysisResults({ item, dataset, runtime, canEditInputs, onEditInputs, embedded = false }:
  AnalysisKindViewProps<"factorAnalysis"> & { embedded?: boolean }) {
  const { t,i18n } = useTranslation();
  const [attempt,setAttempt] = useState(0);
  const dependencies = useMemo(() => ({ ...runtime,
    runFactorAnalysis: (request: Parameters<typeof factorAnalysisService.run>[0]) =>
      (runtime?.runFactorAnalysis ?? factorAnalysisService.run)(request),
  }), [runtime,attempt]);
  const state = useAnalysisExecution(item,dataset,dependencies);
  const r = state.status === "success" && state.analysisKind === "factorAnalysis" ? state.result.result : null;
  const d = item.definition, names = d.variables.map(f => f.name);
  const fmt = new Intl.NumberFormat(i18n.language,{ maximumSignificantDigits: 6 }).format;
  const title = (key: string) => t(`multivariate.factor.${key}`);
  const columns = (keys: string[]) => keys.map((key,i) => ({ key, label: title(key), numeric: i > 0, rowHeader: i === 0 }));
  const matrix = (key: string, labels: string[], values: number[][], headers?: string[]) =>
    <MultivariateRowTable title={title(key)} columns={[...columns([key === "scores" ? "row" : "variable"]),
      ...values[0].map((_,i) => ({ key: String(i), label: headers?.[i] ?? factor(i), numeric: true }))]}
      rows={values.map((row,i) => ({ key: labels[i], cells: [labels[i],...row.map(fmt)] }))} />;
  const content = !dataset ? <AnalysisText role="alert">{t("workspace.analysisSourceMissing")}</AnalysisText>
    : state.status === "error" ? <AnalysisFrame title={title("title")}>
      <AnalysisText role="alert">{state.error}</AnalysisText>
      <AnalysisButton onClick={() => setAttempt(a => a+1)}>{t("multivariate.retry")}</AnalysisButton>
    </AnalysisFrame>
    : !r ? <AnalysisText role="status">{t("multivariate.running")}</AnalysisText>
    : <AnalysisStack>
      <AnalysisFrame title={t("multivariate.summary")}>
        <AnalysisText>{title(d.extraction)} · {title("count")}: {d.factorCount} · {title("rotation")}: {title(d.factorCount === 1 ? "none" : d.rotation)}</AnalysisText>
        <AnalysisText>{title("included")}: {r.rowIds.length} · {title("excluded")}: {r.totalRows-r.rowIds.length} · {title("iterations")}: {r.iterations}</AnalysisText>
        {r.boundary && <AnalysisText role="alert">{title("boundary")}</AnalysisText>}
        {r.converged ? <AnalysisText>{title("converged")}</AnalysisText> : <AnalysisText role="alert">{title("failed")}</AnalysisText>}
        <AnalysisText>{title("rms")}: {fmt(r.rmsResidual)}</AnalysisText>
        <AnalysisText>{r.fit ? `${title("test")}: χ²(${r.df}) = ${fmt(r.fit.statistic)}, p = ${fmt(r.fit.pValue)}`
          : title(d.extraction === "principalAxis" ? "noTest" : "unavailable")}</AnalysisText>
      </AnalysisFrame>
      <AnalysisTable title={title("variance")} columns={columns(["factor","ss","common","total"])}
        rows={r.ss.map((value,i) => ({ key: factor(i), cells: [factor(i),fmt(value),fmt(r.common[i]),fmt(r.total[i])] }))} />
      {matrix("loadings",names,r.loadings)}
      <AnalysisTable title={title("h2")} columns={columns(["variable","h2","uniqueness"])}
        rows={names.map((name,i) => ({ key: name, cells: [name,fmt(r.communalities[i]),fmt(r.uniqueness[i])] }))} />
      <FactorPlots key={`${item.id}-${item.configRevision}`} result={r} names={names} />
      {matrix("unrotated",names,r.unrotated)}
      {matrix("reproduced",names,r.reproduced,names)}
      {matrix("residual",names,r.residual,names)}
      {matrix("scoreCoefficients",names,r.scoreCoefficients)}
      {matrix("scores",r.rowIds,r.scores)}
      <AnalysisMethods><AnalysisText>{title("notes")}</AnalysisText></AnalysisMethods>
    </AnalysisStack>;
  return embedded ? <AnalysisFrame title={item.name}>{content}</AnalysisFrame>
    : <AnalysisShell title={item.name} sourceName={dataset?.name ?? t("workspace.analysisSourceMissing")}
      summary={describeAnalysisDocument(item,dataset ?? null,t)} canEditInputs={!!canEditInputs && !!dataset} onEditInputs={onEditInputs}>{content}</AnalysisShell>;
}
