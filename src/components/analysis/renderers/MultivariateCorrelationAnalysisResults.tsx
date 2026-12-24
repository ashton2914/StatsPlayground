import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { EChartsOption } from "echarts";

import { describeAnalysisDocument } from "@/components/analysis/analysisEditorRegistry";
import type { AnalysisKindViewProps } from "@/components/analysis/analysisViewRegistry";
import { AnalysisButton, AnalysisFrame, AnalysisGraph, AnalysisMethods, AnalysisShell, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import { useAnalysisExecution } from "@/components/analysis/useAnalysisExecution";
import { MultivariateChart } from "@/components/multivariate/MultivariateChart";
import { MultivariateRoles } from "@/components/multivariate/MultivariateRoles";
import { MultivariateRowTable } from "@/components/multivariate/MultivariateRowTable";
import { multivariateCorrelationService } from "@/services/multivariateCorrelationService";
import "@/components/multivariate/multivariate.css";

export function MultivariateCorrelationAnalysisResults({ item, dataset, runtime, canEditInputs, onEditInputs, embedded = false }:
  AnalysisKindViewProps<"multivariateCorrelation"> & { embedded?: boolean }) {
  const { t, i18n } = useTranslation();
  const [attempt, setAttempt] = useState(0);
  const dependencies = useMemo(() => ({ ...runtime,
    runMultivariateCorrelation: (request: Parameters<typeof multivariateCorrelationService.run>[0]) =>
      (runtime?.runMultivariateCorrelation ?? multivariateCorrelationService.run)(request),
  }), [runtime, attempt]);
  const state = useAnalysisExecution(item, dataset, dependencies);
  const result = state.status === "success" && state.analysisKind === "multivariateCorrelation" ? state.result.result : null;
  const variables = item.definition.variables;
  const [selection, setSelection] = useState(() => ({ key: item.id, ids: variables.slice(0, 3).map((f) => f.columnId) }));
  const ids = selection.key === item.id ? selection.ids : variables.slice(0, 3).map((f) => f.columnId);
  const number = new Intl.NumberFormat(i18n.language, { maximumSignificantDigits: 6 });
  const scientific = new Intl.NumberFormat(i18n.language, { notation: "scientific", maximumSignificantDigits: 4 });
  const format = (v: number | null) => v === null ? t("multivariate.unavailable") : number.format(v);
  const formatP = (v: number | null) => v !== null && v > 0 && v < 0.0001 ? scientific.format(v) : format(v);
  const method = t(`multivariate.correlation.methods.${item.definition.method}`);
  const adjusted = item.definition.pAdjustment === "holm";
  const confidence = format(item.definition.confidenceLevel * 100);
  const matrixColumns = [{ key: "variable", label: t("multivariate.variables"), rowHeader: true },
    ...variables.map((f) => ({ key: f.columnId, label: f.name, numeric: true }))];
  const selectedEvidence = result?.pairs.find((pair) => pair.coefficient !== null);
  const pairwiseNote = result?.warnings.includes("pairwiseNotPsd") &&
    !result.pairs.some(pair => pair.count > result.completeRows);
  const content = !dataset ? <AnalysisText role="alert">{t("workspace.analysisSourceMissing")}</AnalysisText>
    : state.status === "error" ? <AnalysisFrame title={t("multivariate.correlation.title")}>
      <AnalysisText role="alert">{state.error}</AnalysisText>
      <AnalysisButton onClick={() => setAttempt((a) => a + 1)}>{t("multivariate.retry")}</AnalysisButton>
    </AnalysisFrame>
    : !result ? <AnalysisText role="status">{t("multivariate.running")}</AnalysisText>
    : <AnalysisStack data-multivariate-correlation-report>
      <AnalysisFrame title={t("multivariate.summary")}>
        <AnalysisText>{t("multivariate.correlation.summary", { rows: result.totalRows, complete: result.completeRows, pairs: result.testFamilySize })}</AnalysisText>
        {selectedEvidence && <AnalysisText>{t("multivariate.correlation.evidence", {
          left: variables[selectedEvidence.left].name, right: variables[selectedEvidence.right].name,
          method, coefficient: format(selectedEvidence.coefficient), n: format(selectedEvidence.count),
          interval: selectedEvidence.confidenceInterval ? t("multivariate.correlation.intervalSummary", {
            confidence, limits: selectedEvidence.confidenceInterval.map(format).join(" – "),
          }) : "",
        })}</AnalysisText>}
        {selectedEvidence && item.definition.method === "pearson" && <AnalysisText>{t("multivariate.correlation.slope", {
          x: variables[selectedEvidence.left].name, y: variables[selectedEvidence.right].name,
        })}</AnalysisText>}
        <AnalysisText>{t("multivariate.correlation.association")}</AnalysisText>
        {result.warnings.filter(w => !(w === "pairwiseNotPsd" && pairwiseNote)
          && !(w === "unadjustedTests" && result.testFamilySize < 2))
          .map((w) => <AnalysisText key={w}>{t(`multivariate.correlation.warnings.${w}`)}</AnalysisText>)}
      </AnalysisFrame>
      <AnalysisTable title={t("multivariate.correlation.coefficients")} ariaLabel={t("multivariate.correlation.coefficients")} width="wide"
        columns={matrixColumns} rows={variables.map((field, i) => ({ key: field.columnId, cells: [field.name,
          ...result.matrix[i].map((cell) => cell.reason ? t(`multivariate.correlation.reasons.${cell.reason}`) : format(cell.coefficient))] }))} />
      <AnalysisTable title={t("multivariate.correlation.counts")} ariaLabel={t("multivariate.correlation.counts")} width="wide"
        columns={matrixColumns} rows={variables.map((field, i) => ({ key: field.columnId, cells: [field.name, ...result.matrix[i].map((cell) => format(cell.count))] }))} />
      <AnalysisGraph title={t("multivariate.correlation.heatmap")} graphRole="correlation-heatmap" strategy={{ mode: "custom", render: () =>
        <MultivariateChart title={t("multivariate.correlation.heatmap")} option={{
          tooltip: { trigger: "item" }, grid: { left: 20, right: 24, bottom: 80, top: 24, containLabel: true },
          xAxis: { type: "category", data: variables.map((v) => v.name), axisLabel: { rotate: 35, interval: 0 } },
          yAxis: { type: "category", data: variables.map((v) => v.name) },
          visualMap: { min: -1, max: 1, orient: "horizontal", left: "center", bottom: 0, inRange: { color: ["#2166ac", "#f7f7f7", "#b2182b"] } },
          series: [{ type: "heatmap", data: result.matrix.flatMap((row, i) => row.flatMap((cell, j) => cell.coefficient === null ? [] : [[j, i, cell.coefficient]])) }],
        } satisfies EChartsOption} /> }} />
      <MultivariateRowTable title={t("multivariate.correlation.inference")}
        columns={["pair", "coefficient", "interval", "n", "p", ...(adjusted ? ["adjustedP"] : []), "decision"].map(key => ({
          key, label: key === "coefficient" ? method : t(`multivariate.correlation.columns.${key}`),
          numeric: ["coefficient", "n", "p", "adjustedP"].includes(key),
        }))}
        rows={result.pairs.map((pair) => ({ key: `${pair.left}-${pair.right}`, cells: [
          `${variables[pair.left].name} / ${variables[pair.right].name}`, format(pair.coefficient),
          pair.confidenceInterval ? pair.confidenceInterval.map(format).join(" ... ") : t(`multivariate.correlation.reasons.${pair.intervalReason}`),
          format(pair.count), pair.pReason ? t(`multivariate.correlation.reasons.${pair.pReason}`) : formatP(pair.pValue),
          ...(adjusted ? [formatP(pair.adjustedPValue)] : []),
          t(pair.significant === null ? "multivariate.unavailable" : pair.significant ? "multivariate.correlation.significant" : "multivariate.correlation.notSignificant"),
        ] }))} />
      <AnalysisTable title={t("multivariate.missing")} columns={[
        { key: "variable", label: t("multivariate.variables"), rowHeader: true },
        { key: "missing", label: t("multivariate.missing") }, { key: "nonFinite", label: t("multivariate.nonFinite") },
      ]} rows={variables.map((field, i) => ({ key: field.columnId, cells: [field.name, result.missingCounts[i], result.nonFiniteCounts[i]] }))} />
      <AnalysisFrame title={t("multivariate.correlation.scatterplots")}>
        <MultivariateRoles fields={variables} selected={variables.filter((f) => ids.includes(f.columnId))} maximum={4}
          label={t("multivariate.correlation.displaySubset")} onChange={(selected) => setSelection({ key: item.id, ids: selected.map((f) => f.columnId) })} />
        <AnalysisText>{t("multivariate.correlation.displayNotice", { count: result.displayRows.length, sampled: t(result.displaySampled ? "multivariate.sampled" : "multivariate.notSampled") })}</AnalysisText>
        <div className="sp-multivariate-scatter">
          {result.pairs.filter((pair) => ids.includes(variables[pair.left].columnId) && ids.includes(variables[pair.right].columnId)).map((pair) => {
            const title = `${variables[pair.left].name} × ${variables[pair.right].name}`;
            return <AnalysisGraph key={title} title={title} graphRole={`scatter-${pair.left}-${pair.right}`} strategy={{ mode: "custom", render: () =>
              <MultivariateChart title={title} option={{
                tooltip: { trigger: "item" }, grid: { left: 40, right: 20, bottom: 45, top: 20, containLabel: true },
                xAxis: { type: "value", name: variables[pair.left].name, nameLocation: "middle", nameGap: 28, scale: true },
                yAxis: { type: "value", name: variables[pair.right].name, scale: true },
                series: [{ type: "scatter", symbolSize: 5, data: result.displayRows.flatMap((row) =>
                  row.values[pair.left] === null || row.values[pair.right] === null ? [] : [{ value: [row.values[pair.left], row.values[pair.right]], name: row.rowId }]) }],
              } satisfies EChartsOption} /> }} />;
          })}
        </div>
      </AnalysisFrame>
      <AnalysisMethods>
        {pairwiseNote && <AnalysisText>{t("multivariate.correlation.warnings.pairwiseNotPsd")}</AnalysisText>}
        <AnalysisText>{t("multivariate.correlation.methodNotes")}</AnalysisText>
        <AnalysisText>{t("multivariate.correlation.intervalNotes", { confidence })}</AnalysisText>
        <AnalysisText>{t("multivariate.correlation.limits")}</AnalysisText>
      </AnalysisMethods>
    </AnalysisStack>;
  return embedded ? <AnalysisFrame title={item.name}>{content}</AnalysisFrame>
    : <AnalysisShell title={item.name} sourceName={dataset?.name ?? t("workspace.analysisSourceMissing")}
      summary={describeAnalysisDocument(item, dataset ?? null, t)} canEditInputs={!!canEditInputs && !!dataset} onEditInputs={onEditInputs}>{content}</AnalysisShell>;
}
