import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { EChartsOption } from "echarts";
import { describeAnalysisDocument } from "@/components/analysis/analysisEditorRegistry";
import type { AnalysisKindViewProps } from "@/components/analysis/analysisViewRegistry";
import { AnalysisButton, AnalysisFrame, AnalysisGraph, AnalysisMethods, AnalysisShell, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import { useAnalysisExecution } from "@/components/analysis/useAnalysisExecution";
import { MultivariateChart } from "@/components/multivariate/MultivariateChart";
import { MultivariateRowTable } from "@/components/multivariate/MultivariateRowTable";
import { Select } from "@/components/ui";
import { principalComponentsService } from "@/services/principalComponentsService";
import type { PrincipalComponentsResult } from "@/types/principalComponents";

function ComponentPlots({ result: r, names }: { result: PrincipalComponentsResult; names: string[] }) {
  const { t } = useTranslation();
  const [axes, setAxes] = useState([0, 1]);
  const [x, y] = axes;
  const pc = (i: number) => `PC${i + 1}`;
  const graph = (id: string, option: EChartsOption) => {
    const title = t(`multivariate.pca.${id}`);
    return <AnalysisGraph title={title} graphRole={`pca-${id}`} strategy={{ mode: "custom", render: () =>
      <MultivariateChart title={title} option={option} /> }} />;
  };
  const grid = { left: 16, right: 44, bottom: 30, top: 42, containLabel: true };
  const plane: EChartsOption = {
    grid, tooltip: { trigger: "item" }, xAxis: { type: "value", name: pc(x) }, yAxis: { type: "value", name: pc(y) },
  };
  const points = (values: number[][], labels: string[]) => values.map((row,i) => ({ name: labels[i], value: [row[x],row[y]] }));
  return <AnalysisStack>
    {graph("scree", { grid, tooltip: { trigger: "axis" }, legend: { show: true },
      xAxis: { type: "category", data: r.eigenvalues.map((_,i) => pc(i)) },
      yAxis: [{ type: "value", min: 0 }, { type: "value", min: 0, max: 100, axisLabel: { formatter: "{value}%" } }],
      series: [{ type: "line", name: t("multivariate.pca.eigenvalue"), data: r.eigenvalues },
        { type: "line", name: t("multivariate.pca.cumulative"), data: r.cumulative, yAxisIndex: 1 }] })}
    {r.retained < 2 ? <AnalysisText>{t("multivariate.pca.single")}</AnalysisText> : <>
      {axes.map((axis,i) => <Select key={i} label={i === 0 ? "X" : "Y"} value={axis}
        onChange={e => setAxes(axes.map((a,j) => i === j ? Number(e.target.value) : a))}>
        {r.coefficients[0].map((_,j) => <option key={j} disabled={axes[1-i] === j} value={j}>{pc(j)}</option>)}
      </Select>)}
      {graph("scorePlot", { ...plane, series: [{ type: "scatter", symbolSize: 6, data: points(r.scores,r.rowIds) }] })}
      {graph("loadingPlot", { ...plane, series: [{ type: "scatter", data: points(r.loadings,names),
        label: { show: true, formatter: "{b}", position: "top" }, labelLayout: { hideOverlap: true } }] })}
      {graph("biplot", { ...plane, series: [
        { type: "scatter", symbolSize: 5, data: points(r.biplotRows,r.rowIds) },
        ...points(r.biplotVariables,names).map(({name,value}) => ({
          type: "line" as const, name, data: [[0,0],value], symbol: "none", endLabel: { show: true, formatter: () => name },
        })),
      ] })}
    </>}
  </AnalysisStack>;
}

export function PrincipalComponentsAnalysisResults({ item, dataset, runtime, canEditInputs, onEditInputs, embedded = false }:
  AnalysisKindViewProps<"principalComponents"> & { embedded?: boolean }) {
  const { t, i18n } = useTranslation();
  const [attempt, setAttempt] = useState(0);
  const dependencies = useMemo(() => ({ ...runtime,
    runPrincipalComponents: (request: Parameters<typeof principalComponentsService.run>[0]) =>
      (runtime?.runPrincipalComponents ?? principalComponentsService.run)(request),
  }), [runtime, attempt]);
  const state = useAnalysisExecution(item, dataset, dependencies);
  const r = state.status === "success" && state.analysisKind === "principalComponents" ? state.result.result : null;
  const names = item.definition.variables.map(f => f.name);
  const retention = item.definition.retention;
  const fmt = new Intl.NumberFormat(i18n.language, { maximumSignificantDigits: 6 }).format;
  const title = (key: string) => t(`multivariate.pca.${key}`);
  const columns = (keys: string[]) => keys.map((key,i) => ({ key, label: title(key), numeric: i > 0, rowHeader: i === 0 }));
  const matrix = (key: string, labels: string[], values: number[][]) => <MultivariateRowTable title={title(key)}
    columns={[...columns([key === "scores" ? "row" : "variable"]), ...values[0].map((_,i) => ({ key: String(i), label: `PC${i+1}`, numeric: true }))]}
    rows={values.map((row,i) => ({ key: labels[i], cells: [labels[i], ...row.map(fmt)] }))} />;
  const content = !dataset ? <AnalysisText role="alert">{t("workspace.analysisSourceMissing")}</AnalysisText>
    : state.status === "error" ? <AnalysisFrame title={title("title")}>
      <AnalysisText role="alert">{state.error}</AnalysisText>
      <AnalysisButton onClick={() => setAttempt(a => a+1)}>{t("multivariate.retry")}</AnalysisButton>
    </AnalysisFrame>
    : !r ? <AnalysisText role="status">{t("multivariate.running")}</AnalysisText>
    : <AnalysisStack>
      <AnalysisFrame title={t("multivariate.summary")}>
        <AnalysisText>{t("multivariate.pca.summary", { retained: r.retained, rank: r.rank, variance: fmt(r.cumulative[r.retained-1]),
          included: r.rowIds.length, excluded: r.totalRows-r.rowIds.length })}</AnalysisText>
        <AnalysisText>{title(item.definition.basis)} · {retention.type === "count" ? `${title("count")}: ${retention.count}` : `${title("target")}: ${fmt(retention.percent)}`}</AnalysisText>
        {r.rank < names.length && <AnalysisText>{title("deficient")}</AnalysisText>}
      </AnalysisFrame>
      <AnalysisTable title={title("spectrum")} columns={columns(["component","eigenvalue","explained","cumulative"])}
        rows={r.eigenvalues.map((value,i) => ({ key: String(i), cells: [`PC${i+1}`,fmt(value),fmt(r.explained[i]),fmt(r.cumulative[i])] }))} />
      <ComponentPlots key={`${item.id}-${item.configRevision}-${r.retained}`} result={r} names={names} />
      {matrix("coefficients",names,r.coefficients)}
      {matrix("loadings",names,r.loadings)}
      <AnalysisTable title={title("preprocessing")} width="wide" columns={columns(["variable","mean","scale","missing","nonFinite"])}
        rows={names.map((name,i) => ({ key: name, cells: [name,fmt(r.means[i]),fmt(r.scales[i]),r.missingCounts[i],r.nonFiniteCounts[i]] }))} />
      {matrix("scores",r.rowIds,r.scores)}
      <AnalysisMethods><AnalysisText>{title("notes")}</AnalysisText></AnalysisMethods>
    </AnalysisStack>;
  return embedded ? <AnalysisFrame title={item.name}>{content}</AnalysisFrame>
    : <AnalysisShell title={item.name} sourceName={dataset?.name ?? t("workspace.analysisSourceMissing")}
      summary={describeAnalysisDocument(item, dataset ?? null, t)} canEditInputs={!!canEditInputs && !!dataset} onEditInputs={onEditInputs}>{content}</AnalysisShell>;
}
