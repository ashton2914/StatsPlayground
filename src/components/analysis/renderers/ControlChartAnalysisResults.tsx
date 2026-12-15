import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { AnalysisButton, AnalysisFrame, AnalysisGraph, AnalysisMethods, AnalysisShell, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import { describeAnalysisDocument } from "@/components/analysis/analysisEditorRegistry";
import type { AnalysisKindViewProps } from "@/components/analysis/analysisViewRegistry";
import { useAnalysisExecution } from "@/components/analysis/useAnalysisExecution";
import { analysisExecutors } from "@/components/analysis/analysisExecutors";
import { controlChartService } from "@/services/controlChartService";
import { dataService } from "@/services/dataService";
import { Select } from "@/components/ui";
import type { ControlChartResponse, ControlChartInspection } from "@/types/controlChart";
import { MsaChart } from "./MsaChart";
import { controlChartOption } from "./controlChartOptions";
import { createImrEvidence, formatControlChartNumber, groupImrRuleEvidence } from "./controlChartDisplay";
import "@/components/controlChart/controlChart.css";

const METHOD_WARNING_CODES = new Set([
  "phaseI", "historicalBaseline", "measurementAssumptions", "memoryAssumptions", "ewmaStartup",
  "runMedianOnly", "binomialApproximation", "poissonApproximation", "constantOpportunity",
]);

export function ControlChartAnalysisResults({ item, dataset, runtime, canEditInputs, onEditInputs }: AnalysisKindViewProps<"controlChart">) {
  const { t, i18n } = useTranslation();
  const state = useAnalysisExecution(item, dataset ?? null, runtime);
  const [details, setDetails] = useState(false);
  const [legend, setLegend] = useState<Record<string, boolean>>({});
  const [inspection, setInspection] = useState<{ result: ControlChartResponse; code: string; index: number;
    data?: ControlChartInspection; error?: string } | null>(null);
  const [copyStatus, setCopyStatus] = useState<{ result: ControlChartResponse; message: string; error: boolean } | null>(null);
  const [evidencePages, setEvidencePages] = useState<{ result: ControlChartResponse; limits: Partial<Record<string, number>> } | null>(null);
  const result = state.status === "success" && state.analysisKind === "controlChart" ? state.result : null;
  const current = useRef(result);
  current.current = result;
  const token = useRef(0);
  useEffect(() => () => { current.current = null; token.current++; }, []);
  const inspect = async (code: string, index: number) => {
    const point = result?.charts.find((c) => c.code === code)?.points[index];
    if (!result || !point) return;
    const request = analysisExecutors.controlChart.createRequest(item, result.generation);
    const id = ++token.current;
    setInspection({ result, code, index });
    try {
      const rowIds = point.rowIds;
      const data = await controlChartService.inspect(request, rowIds);
      const generation = await (runtime?.getDatasetGeneration ?? dataService.getDatasetGeneration)(result.datasetId);
      if (current.current !== result || token.current !== id) return;
      if (generation !== result.generation || (["analysisKind", "analysisId", "datasetId", "generation", "configRevision", "requestFingerprint"] as const)
        .some((key) => data.request[key] !== request[key])
        || JSON.stringify(data.rows.map((r) => r.rowId)) !== JSON.stringify(rowIds)) {
        throw new Error(t("controlChart.imr.stale"));
      }
      setInspection({ result, code, index, data });
    } catch (error) {
      if (current.current === result && token.current === id) setInspection({ result, code, index, error: String(error) });
    }
  };
  const activeInspection = inspection?.result === result ? inspection : null;
  const f = (value: number | null) => formatControlChartNumber(value, i18n.language);
  const imr = result?.imr;
  const warningText = (code: string) => t(imr && code === "phaseI" ? "controlChart.imr.phaseI" : `controlChart.warnings.${code}`);
  const ruleGroups = useMemo(() => groupImrRuleEvidence(imr?.hits ?? []), [imr]);
  const evidenceLimit = (key: string) => (evidencePages?.result === result ? evidencePages.limits[key] : undefined) ?? 30;
  const revealEvidence = (key: string, evidenceResult: ControlChartResponse) => setEvidencePages((previous) => {
    const limits = previous?.result === evidenceResult ? previous.limits : {};
    return { result: evidenceResult, limits: { ...limits, [key]: (limits[key] ?? 30) + 30 } };
  });
  const settings = item.definition.imr;
  const measurement = settings?.measurement || item.definition.response.name;
  const yLabel = `${measurement}${settings?.units ? ` (${settings.units})` : ""}`;
  const charts = useMemo(() => result?.charts.map((chart) => {
    const title = t(`controlChart.series.${chart.code}`);
    return { chart, title, option: controlChartOption(chart, {
      value: imr ? t("msa.value") : title,
      center: t(result.chartType === "run" ? "controlChart.median" : "controlChart.center"),
      lower: t("controlChart.lower"),
      upper: t(result.chartType === "cusum" ? "controlChart.decisionInterval" : "controlChart.upper"),
      signal: t(imr ? "controlChart.imr.flagged" : "controlChart.signal"),
    }, imr ? {
      locale: i18n.language, legend: chart.code === "individuals", selected: legend,
      navigator: settings?.showNavigator ?? false, xLabel: t("controlChart.imr.observation"),
      yLabel: chart.code === "individuals" ? yLabel : `${title}${settings?.units ? ` (${settings.units})` : ""}`,
      signalIndices: new Set(chart.code === "individuals" ? imr.hits.map((hit) => hit.end)
        : chart.points.flatMap((point, index) => point.beyondLimits ? [index] : [])),
      lsl: settings?.lsl, usl: settings?.usl,
      lslLabel: t("controlChart.imr.lsl"), uslLabel: t("controlChart.imr.usl"),
    } : undefined) };
  }) ?? [], [result, imr, settings, legend, yLabel, t, i18n.language]);
  return <AnalysisShell title={item.name} sourceName={dataset?.name ?? t("workspace.analysisSourceMissing")}
    summary={describeAnalysisDocument(item, dataset ?? null, t)} canEditInputs={!!canEditInputs && dataset != null} onEditInputs={onEditInputs}>
    {!dataset ? <AnalysisText role="alert">{t("workspace.analysisSourceMissing")}</AnalysisText>
      : state.status === "error" ? <AnalysisText role="alert">{state.error}</AnalysisText>
      : state.status !== "success" || state.analysisKind !== "controlChart" ? <AnalysisText role="status">{t("controlChart.running")}</AnalysisText>
      : <AnalysisStack data-control-chart-report>
        {state.result.warnings.filter((code) => !METHOD_WARNING_CODES.has(code)).map((code) =>
          <AnalysisText key={code} role="status">{warningText(code)}</AnalysisText>)}
        {imr && <>
          <AnalysisFrame title={t("controlChart.imr.context")}>
            <AnalysisText>{t("controlChart.imr.measurement")}: {measurement} · {t("controlChart.imr.units")}: {settings?.units || t("controlChart.imr.unavailable")}</AnalysisText>
            <AnalysisText>{t("controlChart.imr.source")}: {settings?.source || dataset.name} · {t("controlChart.order")}: {item.definition.order?.name || t("controlChart.rowOrder")}</AnalysisText>
            <AnalysisText>{t("controlChart.imr.specPolicy")}</AnalysisText>
          </AnalysisFrame>
          <AnalysisTable title={t("controlChart.summary")} columns={[
            { key: "chart", label: t("controlChart.chartType"), rowHeader: true },
            { key: "center", label: t("controlChart.imr.summaryCenter"), numeric: true },
            { key: "sigma", label: t("controlChart.imr.sigma"), numeric: true },
            { key: "lower", label: t("controlChart.lower"), numeric: true },
            { key: "upper", label: t("controlChart.upper"), numeric: true },
          ]} rows={state.result.charts.map((c) => ({ key: c.code, cells: [t(`controlChart.series.${c.code}`),
            f(c.points[0]?.center ?? null), c.code === "individuals" ? f(imr.sigma) : "—",
            f(c.points[0]?.lower ?? null), f(c.points[0]?.upper ?? null)] }))} />
          <AnalysisText>{t("controlChart.imr.counts", { points: imr.flaggedPoints, hits: imr.hits.length, mr: imr.movingRangeSignals, specs: imr.specificationExceedances })}</AnalysisText>
          <AnalysisText>{t("controlChart.imr.rulePolicy")}</AnalysisText>
        </>}
        {charts.map(({ chart, title, option }) => {
          return <AnalysisGraph key={chart.code} title={title} graphRole={chart.code} strategy={{ mode: "custom", render: () => <MsaChart
            onPointClick={imr ? (index) => { void inspect(chart.code, index); } : undefined}
            onLegendSelect={imr ? setLegend : undefined}
            preserveInteraction={!!imr} title={title} option={option} /> }} />;
        })}
        {imr && <AnalysisFrame title={t("controlChart.imr.investigation")}>
          <AnalysisText>{t("controlChart.imr.inspectHint")}</AnalysisText>
          <AnalysisFrame title={t("controlChart.imr.ruleEvidence")}>
            <AnalysisText>{t("controlChart.imr.episodePolicy")}</AnalysisText>
            {!ruleGroups.length && <AnalysisText>{t("controlChart.imr.noRuleEvidence")}</AnalysisText>}
            {ruleGroups.map((group) => {
              const rule = t(`controlChart.imr.rules.${group.rule}`);
              const limit = evidenceLimit(group.rule);
              return <AnalysisFrame key={`${result?.analysisId}:${result?.datasetId}:${result?.generation}:${result?.configRevision}:${group.rule}`}
                title={t("controlChart.imr.groupSummary", { rule, hits: group.hitCount, episodes: group.episodes.length })}
                defaultExpanded={false} contentPadding="compact">
                <AnalysisTable title={rule} ariaLabel={rule} framed={false} columns={[
                  { key: "episode", label: t("controlChart.imr.episodeWindow"), rowHeader: true },
                  { key: "hits", label: t("controlChart.imr.hits"), numeric: true },
                  { key: "points", label: t("controlChart.imr.flaggedObservations") },
                ]} rows={group.episodes.slice(0, limit).map((episode) => {
                  const pointKey = `${group.rule}:${episode.start}`;
                  const endpoints = episode.endpoints.slice(0, evidenceLimit(pointKey));
                  return { key: String(episode.start), cells: [
                    `${episode.start + 1}–${episode.end + 1}`, episode.hitCount,
                    <span key="inspect">
                      <Select aria-label={t("controlChart.imr.inspectObservation", {
                        rule, start: episode.start + 1, end: episode.end + 1,
                      })} value={activeInspection?.code === "individuals" && !activeInspection.error && endpoints.includes(activeInspection.index)
                        ? String(activeInspection.index) : ""}
                        onChange={(event) => { void inspect("individuals", Number(event.target.value)); }}>
                        <option value="" disabled>{t("controlChart.imr.inspectCount", { count: episode.endpoints.length })}</option>
                        {endpoints.map((endpoint) => <option key={endpoint} value={endpoint}>{endpoint + 1}</option>)}
                      </Select>
                      {episode.endpoints.length > endpoints.length && <AnalysisButton onClick={() => revealEvidence(pointKey, state.result)}>
                        {t("controlChart.imr.moreObservations")}
                      </AnalysisButton>}
                    </span>,
                  ] };
                })} />
                {group.episodes.length > limit && <AnalysisButton onClick={() => revealEvidence(group.rule, state.result)}>
                  {t("controlChart.imr.showMoreEpisodes")}
                </AnalysisButton>}
              </AnalysisFrame>;
            })}
          </AnalysisFrame>
          {activeInspection && <>
            <AnalysisText>{t(`controlChart.series.${activeInspection.code}`)} · {t("controlChart.imr.observation")}: {activeInspection.index + (activeInspection.code === "movingRange" ? 2 : 1)}
              {" · "}{t("msa.value")}: {f(result?.charts.find((c) => c.code === activeInspection.code)?.points[activeInspection.index].value ?? null)}</AnalysisText>
            {activeInspection.code === "individuals" && imr.hits.filter((hit) => hit.end === activeInspection.index).map((hit) =>
              <AnalysisText key={`${hit.rule}:${hit.start}`}>{t(`controlChart.imr.rules.${hit.rule}`)}: {hit.start + 1}–{hit.end + 1}</AnalysisText>)}
            {activeInspection.error ? <AnalysisText role="alert">{activeInspection.error}</AnalysisText>
              : !activeInspection.data ? <AnalysisText role="status">{t("controlChart.running")}</AnalysisText>
              : <AnalysisTable title={t("controlChart.imr.metadata")} columns={[
                { key: "row", label: t("controlChart.label"), rowHeader: true },
                { key: "column", label: t("controlChart.imr.metadata") },
                { key: "value", label: t("msa.value") },
              ]} rows={activeInspection.data.rows.flatMap((r) => r.values.map((v) => ({ key: `${r.rowId}:${v.column}`,
                cells: [r.rowId, v.column, v.value === null ? t("controlChart.imr.unavailable") : `${v.value}${v.truncated ? "…" : ""}`] })))} />}
          </>}
          <AnalysisButton onClick={async () => {
            try {
              await navigator.clipboard.writeText(JSON.stringify(createImrEvidence(state.result, item.definition), null, 2));
              if (current.current === state.result) setCopyStatus({ result: state.result, message: t("controlChart.imr.copied"), error: false });
            } catch (error) {
              if (current.current === state.result) setCopyStatus({ result: state.result, message: String(error), error: true });
            }
          }}>{t("controlChart.imr.copyEvidence")}</AnalysisButton>
          <AnalysisText>{t("controlChart.imr.aiHint")}</AnalysisText>
          {copyStatus?.result === result && <AnalysisText role={copyStatus.error ? "alert" : "status"}>{copyStatus.message}</AnalysisText>}
        </AnalysisFrame>}
        <AnalysisFrame title={t("controlChart.signals")}>
          <AnalysisTable title={t("controlChart.summary")} columns={[
            { key: "chart", label: t("controlChart.chartType"), rowHeader: true },
            { key: "points", label: t("controlChart.points"), numeric: true },
            { key: "signals", label: t(imr ? "controlChart.imr.flagged" : "controlChart.signal"), numeric: true },
          ]} rows={state.result.charts.map((c) => ({ key: c.code, cells: [
            t(`controlChart.series.${c.code}`), c.points.length, imr && c.code === "individuals" ? imr.flaggedPoints : c.points.filter((p) => p.beyondLimits).length,
          ] }))} />
          <AnalysisButton onClick={() => setDetails(!details)} aria-expanded={details}>{t("controlChart.showData")}</AnalysisButton>
          {details && <AnalysisTable title={t("controlChart.data")} width="wide" columns={[
            { key: "chart", label: t("controlChart.chartType") }, { key: "label", label: t("controlChart.label"), rowHeader: true },
            { key: "value", label: t("msa.value"), numeric: true }, { key: "center", label: t("controlChart.center"), numeric: true },
            { key: "lower", label: t("controlChart.lower"), numeric: true }, { key: "upper", label: t("controlChart.upper"), numeric: true },
            { key: "signal", label: t("controlChart.signal") },
          ]} rows={state.result.charts.flatMap((c) => c.points.map((p, i) => ({ key: `${c.code}:${i}`, cells: [
            t(`controlChart.series.${c.code}`), p.label, f(p.value), f(p.center), f(p.lower), f(p.upper), p.beyondLimits ? t("msa.yes") : "—",
          ] })))} />}
        </AnalysisFrame>
        <AnalysisMethods>
          <AnalysisText>{t(`controlChart.types.${state.result.chartType}`)} · {t("msa.observations")}: {state.result.observations}</AnalysisText>
          {state.result.warnings.filter((code) => METHOD_WARNING_CODES.has(code)).map((code) =>
            <AnalysisText key={code}>{warningText(code)}</AnalysisText>)}
        </AnalysisMethods>
      </AnalysisStack>}
  </AnalysisShell>;
}
