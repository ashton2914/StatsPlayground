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
import { controlChartSettings, type ControlChartResponse, type ControlChartInspection } from "@/types/controlChart";
import { MsaChart } from "./MsaChart";
import { controlChartOption } from "./controlChartOptions";
import { createImrEvidence, createControlChartEvidence, formatControlChartNumber, groupImrRuleEvidence } from "./controlChartDisplay";
import "@/components/controlChart/controlChart.css";

const METHOD_WARNING_CODES = new Set([
  "phaseI", "historicalBaseline", "measurementAssumptions", "memoryAssumptions", "ewmaStartup",
  "runMedianOnly", "runPatterns", "binomialApproximation", "poissonApproximation", "constantOpportunity",
]);

export function ControlChartAnalysisResults({ item, dataset, runtime, canEditInputs, onEditInputs }: AnalysisKindViewProps<"controlChart">) {
  const { t, i18n } = useTranslation();
  const state = useAnalysisExecution(item, dataset ?? null, runtime);
  const [details, setDetails] = useState(false);
  const [expandedRule, setExpandedRule] = useState<{ result: ControlChartResponse; key: string } | null>(null);
  const [legend, setLegend] = useState<Record<string, boolean>>({});
  const [inspection, setInspection] = useState<{ result: ControlChartResponse; code: string; index: number; offset: number;
    data?: ControlChartInspection; error?: string } | null>(null);
  const [copyStatus, setCopyStatus] = useState<{ result: ControlChartResponse; message: string; error: boolean } | null>(null);
  const [evidencePages, setEvidencePages] = useState<{ result: ControlChartResponse; limits: Partial<Record<string, number>> } | null>(null);
  const result = state.status === "success" && state.analysisKind === "controlChart" ? state.result : null;
  const current = useRef(result);
  current.current = result;
  const token = useRef(0);
  useEffect(() => () => { current.current = null; token.current++; }, []);
  const inspect = async (code: string, index: number, offset = 0) => {
    const point = result?.charts.find((c) => c.code === code)?.points[index];
    if (!result || !point) return;
    const request = analysisExecutors.controlChart.createRequest(item, result.generation);
    const id = ++token.current;
    setInspection({ result, code, index, offset });
    try {
      const paged = result.chartType !== "imr";
      const rowIds = paged ? point.rowIds.slice(offset, offset + 25) : point.rowIds;
      const selection = { code, index, offset };
      const data = paged ? await controlChartService.inspectSelection(request, selection)
        : await controlChartService.inspect(request, rowIds);
      const generation = await (runtime?.getDatasetGeneration ?? dataService.getDatasetGeneration)(result.datasetId);
      if (current.current !== result || token.current !== id) return;
      if (generation !== result.generation || (["analysisKind", "analysisId", "datasetId", "generation", "configRevision", "requestFingerprint"] as const)
        .some((key) => data.request[key] !== request[key])
        || JSON.stringify(data.rows.map((r) => r.rowId)) !== JSON.stringify(rowIds)
        || paged && (data.selection?.code !== code || data.selection.index !== index
          || data.selection.offset !== offset || data.totalRows !== point.rowIds.length)) {
        throw new Error(t("controlChart.imr.stale"));
      }
      setInspection({ result, code, index, offset, data });
    } catch (error) {
      if (current.current === result && token.current === id) setInspection({ result, code, index, offset, error: String(error) });
    }
  };
  const activeInspection = inspection?.result === result ? inspection : null;
  const f = (value: number | null) => formatControlChartNumber(value, i18n.language);
  const imr = result?.imr;
  const enhanced = !!imr || !!result?.spc;
  const warningText = (code: string) => t(code === "runPatterns" ? "controlChart.spc.runPolicy"
    : imr && code === "phaseI" ? "controlChart.imr.phaseI" : `controlChart.warnings.${code}`);
  const ruleGroups = useMemo(() => (result?.spc?.flatMap((series) =>
    groupImrRuleEvidence(series.hits).map((group) => ({ ...group, code: series.code })))
    ?? (imr ? groupImrRuleEvidence(imr.hits).map((group) => ({ ...group, code: "individuals" })) : []))
    .map((group) => ({ ...group, observations: group.episodes.flatMap((episode) => episode.endpoints) })), [result, imr]);
  const activeRule = expandedRule?.result === result ? expandedRule.key : null;
  const signalIndices = useMemo(() => new Map(result?.spc?.map((series) =>
    [series.code, new Set(series.hits.map((hit) => hit.end))])), [result]);
  const ruleLabel = (rule: string, code: string) => t(rule === "beyond3" && !["individuals", "xbar"].includes(code)
    ? "controlChart.spc.limitSignal" : `controlChart.imr.rules.${rule}`);
  const groupLabel = (rule: string, code: string) => `${imr && code === "individuals" ? "" : `${t(`controlChart.series.${code}`)} · `}${ruleLabel(rule, code)}`;
  const evidenceLimit = (key: string) => (evidencePages?.result === result ? evidencePages.limits[key] : undefined) ?? 30;
  const revealEvidence = (key: string, evidenceResult: ControlChartResponse) => setEvidencePages((previous) => {
    const limits = previous?.result === evidenceResult ? previous.limits : {};
    return { result: evidenceResult, limits: { ...limits, [key]: (limits[key] ?? 30) + 30 } };
  });
  const settings = controlChartSettings(item.definition);
  const binomial = result?.chartType === "p" || result?.chartType === "np";
  const summary = result?.summary;
  const flagged = result?.spc?.reduce((sum, series) => sum + series.flaggedPoints, 0)
    ?? (imr ? imr.flaggedPoints + imr.movingRangeSignals : 0);
  const hitCount = result?.spc?.reduce((sum, series) => sum + series.hits.length, 0)
    ?? (imr ? imr.hits.length + imr.movingRangeSignals : 0);
  const evaluated = result?.spc ? result.spc.some((series) => series.rules.some((rule) => {
    const criterion = series.criteria?.find((candidate) => candidate.rule === rule);
    return !criterion || criterion.available && (result.charts.find((chart) => chart.code === series.code)?.points.length ?? 0) >= criterion.windowLength;
  })) : !!imr;
  const sizeText = summary?.sampleSize ? summary.sampleSize.constant ? f(summary.sampleSize.minimum)
    : `${f(summary.sampleSize.minimum)}–${f(summary.sampleSize.maximum)}` : null;
  const measurement = settings?.measurement || item.definition.response.name;
  const yLabel = `${measurement}${settings?.units ? ` (${settings.units})` : ""}`;
  const charts = useMemo(() => result?.charts.map((chart, chartIndex) => {
    const title = t(`controlChart.series.${chart.code}`);
    return { chart, title, option: controlChartOption(chart, {
      value: enhanced ? t("msa.value") : title,
      center: t(result.chartType === "run" ? "controlChart.median" : "controlChart.center"),
      lower: t("controlChart.lower"),
      upper: t(result.chartType === "cusum" ? "controlChart.decisionInterval" : "controlChart.upper"),
      signal: t(enhanced ? "controlChart.imr.flagged" : "controlChart.signal"),
      edgeCenter: result.chartType === "run" ? t("controlChart.median") : "CL",
      edgeLower: "LCL", edgeUpper: result.chartType === "cusum" ? "h" : "UCL",
    }, enhanced ? {
      locale: i18n.language, legend: chartIndex === 0, selected: legend,
      navigator: settings?.showNavigator ?? false, xLabel: t(item.definition.subgroup ? "controlChart.spc.subgroup" : "controlChart.imr.observation"),
      yLabel: chartIndex === 0 ? yLabel : `${title}${settings?.units ? ` (${settings.units})` : ""}`,
      signalIndices: signalIndices.get(chart.code) ?? new Set(chart.code === "individuals" && imr ? imr.hits.map((hit) => hit.end)
        : chart.points.flatMap((point, index) => point.beyondLimits ? [index] : [])),
      lsl: settings?.lsl, usl: settings?.usl,
      lslLabel: t("controlChart.imr.lsl"), uslLabel: t("controlChart.imr.usl"),
      observationLabel: t("controlChart.imr.observation"), sourceLabel: t("controlChart.p0.sourceLabel"),
      sizeLabel: t(result.chartType === "u" ? "controlChart.p0.opportunity" : "controlChart.p0.subgroupSize"),
      countLabel: t(["p", "np"].includes(result.chartType) ? "controlChart.p0.defectiveCount" : "controlChart.p0.defectCount"),
    } : undefined) };
  }) ?? [], [result, imr, enhanced, signalIndices, settings, legend, yLabel, item.definition.subgroup, t, i18n.language]);
  return <AnalysisShell title={item.name} sourceName={dataset?.name ?? t("workspace.analysisSourceMissing")}
    summary={describeAnalysisDocument(item, dataset ?? null, t)} canEditInputs={!!canEditInputs && dataset != null} onEditInputs={onEditInputs}>
    {!dataset ? <AnalysisText role="alert">{t("workspace.analysisSourceMissing")}</AnalysisText>
      : state.status === "error" ? <AnalysisText role="alert">{state.error}</AnalysisText>
      : state.status !== "success" || state.analysisKind !== "controlChart" ? <AnalysisText role="status">{t("controlChart.running")}</AnalysisText>
      : <AnalysisStack data-control-chart-report>
        <AnalysisFrame title={t("controlChart.p0.statisticalSummary")} aria-label={t("controlChart.p0.statisticalSummary")}>
          <AnalysisText>{t(flagged ? "controlChart.p0.signalStatus" : evaluated ? "controlChart.p0.noSignals" : "controlChart.p0.noEvaluation", { points: flagged, hits: hitCount })}</AnalysisText>
          <AnalysisTable title={t("controlChart.p0.statisticalSummary")} framed={false} columns={[
            { key: "metric", label: t("msa.metric"), rowHeader: true }, { key: "value", label: t("msa.value"), numeric: true },
          ]} rows={[
            { key: "observations", cells: [t("msa.observations"), f(state.result.observations)] },
            ...(summary ? [{ key: "subgroups", cells: [t(["imr", "run", "ewma", "cusum"].includes(state.result.chartType)
              ? "controlChart.points" : "controlChart.p0.subgroups"), f(summary.subgroupCount)] }] : []),
            ...(sizeText ? [{ key: "n", cells: [t(state.result.chartType === "u" ? "controlChart.p0.opportunity" : "controlChart.p0.subgroupSize"), sizeText] }] : []),
            ...(["totalInspected", "totalDefective", "pooledP", "totalDefects", "totalOpportunity"] as const)
              .flatMap((key) => summary?.[key] != null ? [{ key, cells: [t(`controlChart.p0.${key}`), f(summary[key])] }] : []),
          ]} />
          <AnalysisTable title={t("controlChart.summary")} columns={[
            { key: "chart", label: t("controlChart.chartType"), rowHeader: true },
            { key: "center", label: t(imr ? "controlChart.imr.summaryCenter" : "controlChart.center"), numeric: true },
            { key: "sigma", label: t(imr ? "controlChart.imr.sigma" : "controlChart.spc.sigma"), numeric: true },
            { key: "lower", label: t("controlChart.lower"), numeric: true },
            { key: "upper", label: t("controlChart.upper"), numeric: true },
          ]} rows={state.result.charts.map((c) => ({ key: c.code, cells: [t(`controlChart.series.${c.code}`),
            f(c.points[0]?.center ?? null), f(imr && c.code === "individuals" ? imr.sigma : result?.spc?.find((s) => s.code === c.code)?.sigma ?? null),
            ...(["lower", "upper"] as const).map((key) => c.points.some((p) => p[key] !== c.points[0]?.[key])
              ? t("controlChart.spc.varying") : f(c.points[0]?.[key] ?? null))] }))} />
          {imr && <AnalysisText>{t("controlChart.imr.counts", { points: imr.flaggedPoints, hits: imr.hits.length, mr: imr.movingRangeSignals, specs: imr.specificationExceedances })}</AnalysisText>}
          <AnalysisText>{t(imr ? "controlChart.imr.rulePolicy" : "controlChart.spc.seriesPolicy")}</AnalysisText>
        </AnalysisFrame>
        {state.result.warnings.filter((code) => !METHOD_WARNING_CODES.has(code)).map((code) =>
          <AnalysisText key={code} role="status">{warningText(code)}</AnalysisText>)}
        {result?.spc?.flatMap((series) => series.warnings.map((code) =>
          <AnalysisText key={`${series.code}:${code}`} role="status">{t(`controlChart.series.${series.code}`)}: {t(`controlChart.spc.${code}`)}</AnalysisText>))}
        {enhanced && <>
          <AnalysisFrame title={t("controlChart.p0.inputConfiguration")} aria-label={t("controlChart.p0.inputConfiguration")}>
            <AnalysisText>{t(binomial ? "controlChart.p0.binomialResponse" : ["c", "u"].includes(state.result.chartType)
              ? "controlChart.p0.defectsResponse" : "controlChart.response")}: {item.definition.response.name}</AnalysisText>
            {item.definition.subgroup && <AnalysisText>{t("controlChart.subgroup")}: {item.definition.subgroup.name}</AnalysisText>}
            {["p", "np", "u"].includes(state.result.chartType) && <AnalysisText>
              {t(state.result.chartType === "u" ? "controlChart.p0.opportunity" : "controlChart.p0.subgroupSize")}:{" "}
              {item.definition.sampleSizeColumn ? `${item.definition.sampleSizeColumn.name}${sizeText ? ` (${sizeText})` : ""}`
                : `${f(item.definition.sampleSize)} (${t("controlChart.useConstant")})`}
            </AnalysisText>}
            <AnalysisText>{t("controlChart.imr.measurement")}: {measurement} · {t("controlChart.imr.units")}: {settings?.units || t("controlChart.imr.unavailable")}</AnalysisText>
            <AnalysisText>{t("controlChart.imr.source")}: {settings?.source || dataset.name} · {t("controlChart.order")}: {item.definition.order?.name || t("controlChart.rowOrder")}</AnalysisText>
            {(result?.spc ?? [{ code: "individuals", rules: settings?.rules ?? ["beyond3"] }]).map((series) =>
              <AnalysisText key={series.code}>{t(`controlChart.series.${series.code}`)} · {t("controlChart.imr.preset")}:{" "}
                {series.rules.length ? series.rules.map((rule) => ruleLabel(rule, series.code)).join("; ") : t("controlChart.p0.noRules")}</AnalysisText>)}
            {imr && <AnalysisText>{t("controlChart.imr.specPolicy")}</AnalysisText>}
          </AnalysisFrame>
          {summary && <AnalysisFrame title={t("controlChart.p0.validation")} aria-label={t("controlChart.p0.validation")}>
            {summary.validation.map((finding) => <AnalysisText key={finding.code}>
              {t(`controlChart.p0.${finding.status}`)}: {t(`controlChart.p0.checks.${finding.code}`)}
              {!!finding.affectedCount && ` ${t("controlChart.p0.affected", {
                count: finding.affectedCount, observations: finding.observations.join(", "),
              })}`}
              {finding.affectedCount > finding.observations.length ? ` ${t("controlChart.p0.moreAffected")}` : ""}
            </AnalysisText>)}
          </AnalysisFrame>}
        </>}
        {charts.map(({ chart, title, option }) => {
          return <AnalysisGraph key={chart.code} title={title} graphRole={chart.code} strategy={{ mode: "custom", render: () => <MsaChart
            onPointClick={enhanced ? (index) => { setExpandedRule(null); void inspect(chart.code, index); } : undefined}
            onLegendSelect={enhanced ? setLegend : undefined}
            preserveInteraction={enhanced} title={title} option={option} /> }} />;
        })}
        <AnalysisFrame title={t("controlChart.signals")} aria-label={t("controlChart.signals")}>
          {enhanced && <>
          <AnalysisFrame key={`${state.result.datasetId}:${state.result.generation}:${state.result.configRevision}:${state.result.requestFingerprint}`}
            title={t("controlChart.imr.ruleEvidence")} defaultExpanded={ruleGroups.length > 0}>
            {!ruleGroups.length && <AnalysisText>{t(evaluated ? "controlChart.imr.noRuleEvidence" : "controlChart.p0.noEvaluation")}</AnalysisText>}
            <AnalysisTable title={t("controlChart.imr.ruleEvidence")} ariaLabel={t("controlChart.imr.ruleEvidence")} framed={false} columns={[
              { key: "rule", label: t("controlChart.p0.rule"), rowHeader: true },
              { key: "observations", label: t("controlChart.imr.flaggedObservations") },
              { key: "count", label: t("controlChart.spc.signalCount"), numeric: true },
            ]} rows={ruleGroups.map((group) => {
              const key = `${group.code}:${group.rule}`;
              const observations = group.observations.slice(0, 30)
                .map((index) => index + (group.code === "movingRange" ? 2 : 1)).join(", ");
              return { key, cells: [
                <AnalysisButton key="toggle" aria-expanded={activeRule === key}
                  aria-label={t("controlChart.imr.groupSummary", {
                    rule: groupLabel(group.rule, group.code), hits: group.hitCount, episodes: group.episodes.length,
                  })}
                  onClick={() => {
                    setExpandedRule(activeRule === key ? null : { result: state.result, key });
                    setInspection(null);
                    token.current++;
                  }}>{groupLabel(group.rule, group.code)}</AnalysisButton>,
                group.observations.length > 30 ? t("controlChart.p0.observationPreview", { observations }) : observations,
                group.observations.length,
              ] };
            })} />
            {ruleGroups.filter((group) => activeRule === `${group.code}:${group.rule}`).map((group) => {
              const rule = groupLabel(group.rule, group.code);
              const offset = group.code === "movingRange" ? 2 : 1;
              const groupKey = `${group.code}:${group.rule}`;
              const limit = evidenceLimit(groupKey);
              const criterion = result?.spc?.find((series) => series.code === group.code)?.criteria?.find((c) => c.rule === group.rule);
              return <AnalysisStack key={groupKey}>
                <AnalysisText>{t("controlChart.imr.episodePolicy")}</AnalysisText>
                <AnalysisText>{ruleLabel(group.rule, group.code)}
                  {criterion ? ` · ${t("controlChart.p0.window", { count: criterion.windowLength })}` : ""}
                </AnalysisText>
                {criterion ? <>
                  <AnalysisText>{t("controlChart.p0.basis")}: {t(`controlChart.p0.${criterion.basis}`)}</AnalysisText>
                  {criterion.lower != null && criterion.upper != null && <AnalysisText>
                    {t("controlChart.p0.zone")}: [{f(criterion.lower)}, {f(criterion.upper)}]
                  </AnalysisText>}
                </> : <AnalysisText>{t("controlChart.p0.criteriaUnavailable")}</AnalysisText>}
                <AnalysisTable title={rule} ariaLabel={rule} framed={false} columns={[
                  { key: "episode", label: t("controlChart.imr.episodeWindow"), rowHeader: true },
                  { key: "hits", label: t("controlChart.imr.hits"), numeric: true },
                  { key: "points", label: t("controlChart.imr.flaggedObservations") },
                ]} rows={group.episodes.slice(0, limit).map((episode) => {
                  const pointKey = `${groupKey}:${episode.start}`;
                  const endpoints = episode.endpoints.slice(0, evidenceLimit(pointKey));
                  return { key: String(episode.start), cells: [
                    `${episode.start + offset}–${episode.end + offset}`, episode.hitCount,
                    <span key="inspect">
                      <Select aria-label={t("controlChart.imr.inspectObservation", {
                        rule, start: episode.start + offset, end: episode.end + offset,
                      })} value={activeInspection?.code === group.code && !activeInspection.error && endpoints.includes(activeInspection.index)
                        ? String(activeInspection.index) : ""}
                        onChange={(event) => { void inspect(group.code, Number(event.target.value)); }}>
                        <option value="" disabled>{t("controlChart.imr.inspectCount", { count: episode.endpoints.length })}</option>
                        {endpoints.map((endpoint) => <option key={endpoint} value={endpoint}>{endpoint + offset}</option>)}
                      </Select>
                      {episode.endpoints.length > endpoints.length && <AnalysisButton onClick={() => revealEvidence(pointKey, state.result)}>
                        {t("controlChart.imr.moreObservations")}
                      </AnalysisButton>}
                    </span>,
                  ] };
                })} />
                {group.episodes.length > limit && <AnalysisButton onClick={() => revealEvidence(groupKey, state.result)}>
                  {t("controlChart.imr.showMoreEpisodes")}
                </AnalysisButton>}
              </AnalysisStack>;
            })}
          </AnalysisFrame>
          {activeInspection && <>
            <AnalysisText>{t(`controlChart.series.${activeInspection.code}`)} · {t("controlChart.imr.observation")}: {activeInspection.index + (activeInspection.code === "movingRange" ? 2 : 1)}
              {" · "}{t("msa.value")}: {f(result?.charts.find((c) => c.code === activeInspection.code)?.points[activeInspection.index].value ?? null)}</AnalysisText>
            {(() => {
              const chart = result?.charts.find((series) => series.code === activeInspection.code);
              const point = chart?.points[activeInspection.index];
              return point && <>
                <AnalysisText>{t("controlChart.p0.actual")}: {f(point.value)}</AnalysisText>
                {point.lower != null && point.upper != null && <AnalysisText>
                  {t("controlChart.p0.threshold")}: {t("controlChart.p0.pointLimits")} [{f(point.lower)}, {f(point.upper)}]
                </AnalysisText>}
              </>;
            })()}
            {(activeInspection.code === "individuals" && imr ? imr.hits : result?.spc?.find((s) => s.code === activeInspection.code)?.hits ?? [])
              .filter((hit) => hit.end === activeInspection.index
                && (!activeRule || activeRule === `${activeInspection.code}:${hit.rule}`)).map((hit) => {
                const chart = result?.charts.find((series) => series.code === activeInspection.code);
                const criterion = result?.spc?.find((series) => series.code === activeInspection.code)?.criteria?.find((c) => c.rule === hit.rule);
                const offset = activeInspection.code === "movingRange" ? 2 : 1;
                const title = `${t("controlChart.p0.originalWindow")}: ${ruleLabel(hit.rule, activeInspection.code)} ${hit.start + offset}–${hit.end + offset}`;
                return <AnalysisFrame key={`${hit.rule}:${hit.start}`} title={title} contentPadding="compact">
                  <AnalysisText>{ruleLabel(hit.rule, activeInspection.code)}: {hit.start + offset}–{hit.end + offset}</AnalysisText>
                  {criterion && <AnalysisText>{t("controlChart.p0.basis")}: {t(`controlChart.p0.${criterion.basis}`)}
                    {criterion.lower != null && criterion.upper != null ? ` · ${t("controlChart.p0.zone")}: [${f(criterion.lower)}, ${f(criterion.upper)}]` : ""}
                  </AnalysisText>}
                  <AnalysisTable title={title} ariaLabel={title} framed={false} columns={[
                    { key: "observation", label: t("controlChart.imr.observation"), rowHeader: true },
                    { key: "label", label: t("controlChart.p0.sourceLabel") },
                    { key: "value", label: t("controlChart.p0.actual"), numeric: true },
                    { key: "basis", label: t("controlChart.p0.basis"), numeric: true },
                    { key: "source", label: t("controlChart.p0.sourceRows") },
                  ]} rows={(chart?.points.slice(hit.start, hit.end + 1) ?? []).map((p, index) => ({
                    key: String(hit.start + index), cells: [hit.start + index + offset, p.label, f(p.value),
                      criterion?.basis === "standardized" ? f(p.standardizedValue ?? null) : f(p.value),
                      `${p.rowIds.slice(0, 3).join(", ")}${p.rowIds.length > 3 ? ` … (${p.rowIds.length})` : ""}`],
                  }))} />
                </AnalysisFrame>;
              })}
            {activeInspection.error ? <AnalysisText role="alert">{activeInspection.error}</AnalysisText>
              : !activeInspection.data ? <AnalysisText role="status">{t("controlChart.running")}</AnalysisText>
              : <><AnalysisTable title={t("controlChart.imr.metadata")} columns={[
                { key: "row", label: t("controlChart.label"), rowHeader: true },
                { key: "column", label: t("controlChart.imr.metadata") },
                { key: "value", label: t("msa.value") },
              ]} rows={activeInspection.data.rows.flatMap((r) => r.values.map((v) => ({ key: `${r.rowId}:${v.column}`,
                cells: [r.rowId, v.column, v.value === null ? t("controlChart.imr.unavailable") : `${v.value}${v.truncated ? "…" : ""}`] })))} />
                {activeInspection.data.selection && <>
                  <AnalysisText>{t("controlChart.spc.inspectionPage", { start: activeInspection.offset + 1,
                    end: activeInspection.offset + activeInspection.data.rows.length, total: activeInspection.data.totalRows,
                    label: result?.charts.find((c) => c.code === activeInspection.code)?.points[activeInspection.index]?.label })}</AnalysisText>
                  <AnalysisButton disabled={activeInspection.offset === 0} onClick={() => { void inspect(activeInspection.code, activeInspection.index, Math.max(0, activeInspection.offset - 25)); }}>{t("controlChart.spc.previousRows")}</AnalysisButton>
                  <AnalysisButton disabled={activeInspection.offset + activeInspection.data.rows.length >= (activeInspection.data.totalRows ?? 0)}
                    onClick={() => { void inspect(activeInspection.code, activeInspection.index, activeInspection.offset + 25); }}>{t("controlChart.spc.nextRows")}</AnalysisButton>
                </>}
              </>}
          </>}
          <AnalysisButton onClick={async () => {
            try {
              await navigator.clipboard.writeText(JSON.stringify(imr ? createImrEvidence(state.result, item.definition)
                : createControlChartEvidence(state.result, item.definition), null, 2));
              if (current.current === state.result) setCopyStatus({ result: state.result, message: t("controlChart.imr.copied"), error: false });
            } catch (error) {
              if (current.current === state.result) setCopyStatus({ result: state.result, message: String(error), error: true });
            }
          }}>{t("controlChart.imr.copyEvidence")}</AnalysisButton>
          {copyStatus?.result === result && <AnalysisText role={copyStatus.error ? "alert" : "status"}>{copyStatus.message}</AnalysisText>}
          </>}
          <AnalysisButton onClick={() => setDetails(!details)} aria-expanded={details}>{t("controlChart.showData")}</AnalysisButton>
          {details && <AnalysisTable title={t("controlChart.data")} width="wide" columns={[
            { key: "chart", label: t("controlChart.chartType") }, { key: "label", label: t("controlChart.label"), rowHeader: true },
            { key: "value", label: t("msa.value"), numeric: true }, { key: "center", label: t("controlChart.center"), numeric: true },
            { key: "lower", label: t("controlChart.lower"), numeric: true }, { key: "upper", label: t("controlChart.upper"), numeric: true },
            { key: "signal", label: t("controlChart.signal") },
          ]} rows={state.result.charts.flatMap((c) => c.points.map((p, i) => ({ key: `${c.code}:${i}`, cells: [
            t(`controlChart.series.${c.code}`), p.label, f(p.value), f(p.center), f(p.lower), f(p.upper),
            (signalIndices.get(c.code)?.has(i) ?? (imr && c.code === "individuals" ? imr.hits.some((h) => h.end === i) : p.beyondLimits)) ? t("msa.yes") : "—",
          ] })))} />}
        </AnalysisFrame>
        <AnalysisMethods>
          <AnalysisText>{t(`controlChart.types.${state.result.chartType}`)} · {t("msa.observations")}: {state.result.observations}</AnalysisText>
          {state.result.warnings.filter((code) => METHOD_WARNING_CODES.has(code)).map((code) =>
            <AnalysisText key={code}>{warningText(code)}</AnalysisText>)}
          {enhanced && <AnalysisText>{t("controlChart.imr.aiHint")}</AnalysisText>}
        </AnalysisMethods>
      </AnalysisStack>}
  </AnalysisShell>;
}
