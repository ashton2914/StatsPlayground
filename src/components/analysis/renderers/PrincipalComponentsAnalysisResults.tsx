import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { EChartsOption } from "echarts";
import { describeAnalysisDocument } from "@/components/analysis/analysisEditorRegistry";
import type { AnalysisKindViewProps } from "@/components/analysis/analysisViewRegistry";
import { AnalysisButton, AnalysisFrame, AnalysisGraph, AnalysisMethods, AnalysisShell, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import { useAnalysisExecution } from "@/components/analysis/useAnalysisExecution";
import { MultivariateChart } from "@/components/multivariate/MultivariateChart";
import { MultivariateRowTable } from "@/components/multivariate/MultivariateRowTable";
import { Checkbox, Select } from "@/components/ui";
import { principalComponentsService } from "@/services/principalComponentsService";
import type { PrincipalComponentsDefinition, PrincipalComponentsResult } from "@/types/principalComponents";
import "@/components/multivariate/multivariate.css";

const pc = (i: number) => `PC${i + 1}`;
const grid = { left: 16, right: 44, bottom: 30, top: 42, containLabel: true };

function ComponentPlots({ result: r, names, retention }: {
  result: PrincipalComponentsResult; names: string[]; retention: PrincipalComponentsDefinition["retention"];
}) {
  const { t, i18n } = useTranslation();
  const fmt = new Intl.NumberFormat(i18n.language, { maximumSignificantDigits: 6 }).format;
  const [axes, setAxes] = useState([0, 1]);
  const [showBiplot, setShowBiplot] = useState(false);
  const [x, y] = axes;
  const shown = r.retained >= 2 ? axes : [];
  const associations = (shown.length ? shown : [0]).map(axis => {
    const strongest = names.map((name, i) => ({ name, loading: r.loadings[i][axis] }))
      .filter(v => v.loading !== 0)
      .sort((a,b) => Math.abs(b.loading) - Math.abs(a.loading)).slice(0, 2);
    return `${pc(axis)}: ${strongest.map(v => `${v.name} (${fmt(v.loading)})`).join(", ")}`;
  });
  const graph = (id: string, option: EChartsOption) => {
    const title = t(`multivariate.pca.${id}`);
    return <AnalysisGraph title={title} graphRole={`pca-${id}`} strategy={{ mode: "custom", render: () =>
      <MultivariateChart title={title} option={option} /> }} />;
  };
  const plane: EChartsOption = {
    grid, tooltip: { trigger: "item", confine: true, extraCssText: "max-width: 90%; white-space: normal; overflow-wrap: anywhere;" },
    xAxis: { type: "value", name: pc(x) }, yAxis: { type: "value", name: pc(y) },
  };
  const points = (values: number[][], labels: string[]) => values.map((row,i) => ({ name: labels[i], value: [row[x],row[y]] }));
  const rows = (values: number[][]) => values.map((row,i) => ({
    name: `${t("multivariate.pca.row")}: ${r.rowIds[i]}`, value: [row[x],row[y]],
  }));
  const variance = fmt(r.cumulative[r.retained - 1]);
  return <AnalysisStack>
    <AnalysisFrame title={`${t("multivariate.summary")} · ${t("multivariate.pca.summary", {retained:r.retained, shown:shown.length})}`}>
      <AnalysisText>{retention.type === "count" ? t("multivariate.pca.fixedSummary", {variance})
        : t(r.retained === 1 ? "multivariate.pca.targetSingle" : "multivariate.pca.targetSummary",
          { target: fmt(retention.percent), variance, retained: r.retained })}</AnalysisText>
      <AnalysisText>{t("multivariate.pca.associations", { associations: associations.join("; ") })}</AnalysisText>
      <AnalysisText>{shown.length ? t("multivariate.pca.shown", { x:pc(x), y:pc(y), retained:r.retained })
        : t("multivariate.pca.single")}</AnalysisText>
      {r.totalRows > r.rowIds.length && <AnalysisText>{t("multivariate.pca.rows", {included:r.rowIds.length, excluded:r.totalRows-r.rowIds.length})}</AnalysisText>}
      {r.rank < names.length && <AnalysisText>{t("multivariate.pca.deficient")}</AnalysisText>}
    </AnalysisFrame>
    {shown.length > 0 && <>
      <div className="sp-pca-controls">{axes.map((axis,i) => <Select key={i} label={i === 0 ? "X" : "Y"} value={axis}
        onChange={e => setAxes(axes.map((a,j) => i === j ? Number(e.target.value) : a))}>
        {r.coefficients[0].map((_,j) => <option key={j} disabled={axes[1-i] === j} value={j}>{pc(j)}</option>)}
      </Select>)}
        <Checkbox checked={showBiplot} onChange={e => setShowBiplot(e.target.checked)}>{t("multivariate.pca.showBiplot")}</Checkbox>
      </div>
      <div className="sp-multivariate-scatter sp-pca-plots">
        {graph("scorePlot", { ...plane, series: [{ type: "scatter", symbolSize: 6, data: rows(r.scores) }] })}
        {graph("loadingPlot", { ...plane, series: [{ type: "scatter", data: points(r.loadings,names),
          label: { show: true, formatter: "{b}", position: "top", width: 110, overflow: "truncate" }, labelLayout: { hideOverlap: true } }] })}
      </div>
      {showBiplot && graph("biplot", { ...plane, series: [
        { type: "scatter", symbolSize: 5, data: rows(r.biplotRows) },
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
      <ComponentPlots key={`${item.id}-${item.configRevision}-${r.retained}`} result={r} names={names} retention={retention} />
      <AnalysisFrame title={title("details")} defaultExpanded={false} className="sp-pca-details">
        <AnalysisText>{title(item.definition.basis)} · {t("multivariate.pca.rank",{rank:r.rank})} · {t("multivariate.pca.rows",{
          included:r.rowIds.length, excluded:r.totalRows-r.rowIds.length })}</AnalysisText>
        <AnalysisTable title={title("spectrum")} ariaLabel={title("spectrum")} columns={columns(["component","eigenvalue","explained","cumulative"])}
          rows={r.eigenvalues.map((value,i) => ({ key: String(i), cells: [pc(i),fmt(value),fmt(r.explained[i]),fmt(r.cumulative[i])] }))} />
        <AnalysisGraph title={title("scree")} graphRole="pca-scree" strategy={{mode:"custom",render:() =>
          <MultivariateChart title={title("scree")} option={{grid, tooltip: { trigger: "axis" }, legend: { show: true },
            xAxis: { type: "category", data: r.eigenvalues.map((_,i) => pc(i)) },
            yAxis: [{ type: "value", min: 0 }, { type: "value", min: 0, max: 100, axisLabel: { formatter: "{value}%" } }],
            series: [{ type: "line", name: title("eigenvalue"), data: r.eigenvalues },
              { type: "line", name: title("cumulative"), data: r.cumulative, yAxisIndex: 1 }] }} /> }} />
      </AnalysisFrame>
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
