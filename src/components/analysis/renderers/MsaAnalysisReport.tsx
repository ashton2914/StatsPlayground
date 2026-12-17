import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { EChartsOption } from "echarts";

import { AnalysisButton, AnalysisFrame, AnalysisGraph, AnalysisMethods, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import type { AnalysisExecutionState } from "@/components/analysis/useAnalysisExecution";
import { Checkbox, Select } from "@/components/ui";
import { MSA_DIAGNOSTIC_DEFAULTS, msaCategory, type MsaChartPreferences, type MsaResponse } from "@/types/msa";
import type { MsaEmpShiftSettings } from "@/types/msaEmpShift";
import { MsaChart } from "./MsaChart";
import { MsaTypeIReport } from "./MsaTypeIReport";
import { MsaNestedReport } from "./MsaNestedReport";
import { MsaEmpGrrReport } from "./MsaEmpGrrReport";
import { MsaEmpResolutionReport } from "./MsaEmpResolutionReport";
import { MsaEmpComparisons } from "./MsaEmpComparisons";
import { MsaEmpLinearityReport } from "./MsaEmpLinearityReport";
import { MsaEmpMisclassificationReport } from "./MsaEmpMisclassificationReport";
import { MsaEmpShiftProfiler } from "./MsaEmpShiftProfiler";
import type { MsaEmpShiftDependencies } from "./useMsaEmpShiftProfiler";
import { agreementOption, biasOption, componentOption, confusionOption, gaugePatternOption, histogramOption, operatorMeansOption, stabilityOption, subgroupOption } from "./msaChartOptions";

const METHOD_WARNING_CODES = new Set([
  "randomEffectsNormalIndependent", "empCoreScope", "averageRangeConvention", "stabilityPhaseILimitsThreeSigma",
]);

export interface MsaShiftReportProps {
  settings?:MsaEmpShiftSettings; sourceVersion:string; runtime?:Partial<MsaEmpShiftDependencies>;
  onChange?:(settings:MsaEmpShiftSettings)=>void; onSave?:(settings:MsaEmpShiftSettings)=>void;
  saveStatus?:"saving"|"failed"; onRetry?:()=>void; defaultExpanded?:boolean;
}

export function MsaAnalysisReport({ state, datasetMissing, preferences, preferenceSaveStatus, onRetryPreferences, onPreferencesChange, shift }: {
  state: AnalysisExecutionState; datasetMissing: boolean;
  preferences?: MsaChartPreferences;
  preferenceSaveStatus?: "saving" | "failed";
  onRetryPreferences?: () => void;
  onPreferencesChange?: (preferences: MsaChartPreferences) => void;
  shift?:MsaShiftReportProps;
}) {
  const { t, i18n } = useTranslation();
  const [showExclusions, setShowExclusions] = useState(false);
  if (datasetMissing) return <AnalysisText role="alert">{t("workspace.analysisSourceMissing")}</AnalysisText>;
  if (state.status === "error") {
    const key = ["rangeRequiresBalancedCrossed", "rangeConstantsUnsupported"].find((code) => state.error.includes(`msa.${code}`));
    return <AnalysisText role="alert">{key ? t(`msa.${key}`) : state.error}</AnalysisText>;
  }
  if (state.status !== "success" || state.analysisKind !== "msa") return <AnalysisText role="status">{t("msa.running")}</AnalysisText>;
  const result = state.result;
  const warningText = (code: string) => t(code === "averageRangeConvention" ? "msa.averageRangeConvention" : `msa.${code.startsWith("emp") ? "emp" : "warnings"}.${code}`);
  const shiftBasis = result.empShiftBasis;
  const emp = result.emp;
  const format = (v: number | null) => v == null ? "—" : new Intl.NumberFormat(i18n.language, { maximumSignificantDigits: 6 }).format(v);
  const label = (code: string) => {
    const [base, ...suffix] = code.split(":");
    return `${t(`msa.metrics.${base}`, { defaultValue: base })}${suffix.length ? ` (${suffix.join(":")})` : ""}`;
  };
  const components = result.components.length > 0 && <AnalysisFrame title={t("msa.components")} defaultExpanded={!!result.nested}>
    {result.nested && <AnalysisText>{t("msa.nested.componentTotals")}</AnalysisText>}
    <AnalysisTable title={t("msa.components")} ariaLabel={t("msa.components")} framed={false} width="wide"
      columns={["source", "variance", "standardDeviation", "studyVariation", "contributionPercent", "studyPercent", "tolerancePercent", "boundary"].map((key) => ({ key, label: t(`msa.columns.${key}`), numeric: key !== "source" && key !== "boundary", rowHeader: key === "source" }))}
      rows={result.components.map((c) => ({ key: c.source, cells: [
        t(`msa.sources.${c.source}`, { defaultValue: c.source }), format(c.variance), format(c.standardDeviation), format(c.studyVariation),
        format(c.contributionPercent), format(c.studyPercent), format(c.tolerancePercent), c.boundary ? t("msa.yes") : "—",
      ] }))} />
    {result.nested && <AnalysisMethods>
      <AnalysisText>{t("msa.nested.contributionDefinition")}</AnalysisText>
      <AnalysisText>{t("msa.nested.studyDefinition")}</AnalysisText>
      <AnalysisText>{t("msa.nested.percentageExample")}</AnalysisText>
    </AnalysisMethods>}
  </AnalysisFrame>;
  return (
    <AnalysisStack data-msa-report>
      {result.study === "typeI" && <MsaTypeIReport result={result} />}
      {result.nested && <MsaNestedReport result={result} format={format}>{components}</MsaNestedReport>}
      {result.warnings.filter((code) => !METHOD_WARNING_CODES.has(code)).map((code) =>
        <AnalysisText key={code} role="status">{warningText(code)}</AnalysisText>)}
      {emp && <AnalysisFrame title={t("msa.emp.title")}>
        <AnalysisText>{t(`msa.emp.${emp.basis}`)}</AnalysisText>
        <AnalysisTable title={t("msa.summary")} columns={[
          { key: "metric", label: t("msa.metric"), rowHeader: true }, { key: "value", label: t("msa.value"), numeric: true },
        ]} rows={([
          "testRetestError", "degreesOfFreedom", "probableError", "intraclassNoBias", "intraclassWithBias", "biasImpact",
          ...(emp.intraclassWithInteraction != null ? ["intraclassWithInteraction", "biasInteractionImpact"] as const : []),
        ] as const).map((key) => ({ key, cells: [t(`msa.emp.${key}`), format(emp[key])] }))} />
        <AnalysisText>{t("msa.emp.currentClass")}: {emp.currentClass == null ? "—" : t(`msa.emp.class${emp.currentClass}`)}</AnalysisText>
        <AnalysisText>{t("msa.emp.potentialClass")}: {emp.potentialClass == null ? "—" : t(`msa.emp.class${emp.potentialClass}`)}</AnalysisText>
        {emp.degreesOfFreedom == null && <AnalysisText>{t("msa.emp.dfUnavailable")}</AnalysisText>}
        <AnalysisText>{t("msa.emp.componentBasis")}</AnalysisText>
      </AnalysisFrame>}
      {result.empReports && <>
        <MsaEmpGrrReport report={result.empReports.empGaugeRr} format={format} />
        <MsaEmpGrrReport report={result.empReports.aiagGaugeRr} format={format}
          display={preferences?.emp} disabled={preferenceSaveStatus === "saving"}
          onDisplayChange={onPreferencesChange ? (patch) => onPreferencesChange({
            ...preferences, emp: { ...preferences?.emp, ...patch },
          }) : undefined} />
        <MsaEmpResolutionReport report={result.empReports.effectiveResolution} format={format} />
        {result.empReports.misclassification && <MsaEmpMisclassificationReport report={result.empReports.misclassification} format={format} />}
        {result.empReports.comparisons && <MsaEmpComparisons reports={result.empReports.comparisons} format={format}
          display={preferences?.comparisons} disabled={preferenceSaveStatus === "saving"}
          onDisplayChange={onPreferencesChange ? (patch) => onPreferencesChange({
            ...preferences, comparisons: { ...preferences?.comparisons, ...patch },
          }) : undefined} />}
        {result.empReports.linearity && <MsaEmpLinearityReport report={result.empReports.linearity} format={format}
          display={preferences?.linearity} disabled={preferenceSaveStatus === "saving"}
          onDisplayChange={onPreferencesChange ? (patch) => onPreferencesChange({
            ...preferences, linearity: { ...preferences?.linearity, ...patch },
          }) : undefined} />}
      </>}
      {shiftBasis && <MsaEmpShiftProfiler result={result} basis={shiftBasis}
        settings={shift?.settings ?? shiftBasis.defaults} format={format}
        sourceVersion={shift?.sourceVersion ?? String(result.generation)} runtime={shift?.runtime}
        onChange={shift?.onChange} saveStatus={shift?.saveStatus} onRetry={shift?.onRetry}
        defaultExpanded={shift?.defaultExpanded}
        onSave={shift?.onSave ? ()=>shift.onSave?.(shift.settings ?? shiftBasis.defaults) : undefined} />}
      {result.emp && !result.empShiftBasis && <AnalysisFrame title={t("msa.shift.title")} defaultExpanded={false}>
        <AnalysisText role="status">{t("msa.shift.basisUnavailable")}</AnalysisText>
      </AnalysisFrame>}
      {(result.study !== "typeI" || !result.typeI) && <MsaCoreCharts key={`${result.analysisId}:${result.study}`} result={result} preferences={preferences}
        preferenceSaveStatus={preferenceSaveStatus} onRetryPreferences={onRetryPreferences} onPreferencesChange={onPreferencesChange} />}
      {result.metrics.length > 0 && <AnalysisTable title={t("msa.summary")} columns={[
        { key: "metric", label: t("msa.metric"), rowHeader: true }, { key: "value", label: t("msa.value"), numeric: true },
      ]} rows={result.metrics.filter((m) => result.study !== "typeI" || !["endpointChange","hysteresis",...(result.typeI ? ["cg","cgk"] : [])].includes(m.code))
        .map((m) => ({ key: m.code, cells: [label(m.code), <span title={m.unavailableReason ? t("msa.unavailable") : undefined}>{format(m.value)}</span>] }))} />}
      {!result.nested && components}
      {result.agreements.length > 0 && <AnalysisTable title={t("msa.agreement")} width="wide"
        columns={["comparison", "inspected", "matched", "agreement", "lower", "upper", "kappa"].map((key) => ({ key, label: t(`msa.columns.${key}`), numeric: key !== "comparison", rowHeader: key === "comparison" }))}
        rows={result.agreements.map((a, index) => ({ key: a.id ?? String(index), cells: [
          a.operators?.length ? `${t(`msa.metrics.${a.comparison.split(":")[0]}`)} (${JSON.stringify(a.operators)})` : label(a.comparison),
          a.inspected, a.matched, format(a.agreement), format(a.lower), format(a.upper), format(a.kappa),
        ] }))} />}
      {result.dispersion && <AnalysisFrame title={t("msa.dispersion.subgroups")} defaultExpanded={false}>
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
      </AnalysisFrame>}
      <AnalysisFrame title={t("msa.exclusions")}>
        <AnalysisText>{t("msa.excludedCount", { count: result.exclusions.length })}</AnalysisText>
        <AnalysisButton onClick={() => setShowExclusions(!showExclusions)} aria-expanded={showExclusions}>{t("msa.showExclusions")}</AnalysisButton>
        {showExclusions && <AnalysisTable title={t("msa.exclusions")} columns={[{ key: "row", label: t("msa.row") }, { key: "reason", label: t("msa.reason") }]}
          rows={result.exclusions.map((e) => ({ key: e.rowId, cells: [e.rowId, t(`msa.exclusionReasons.${e.reason}`)] }))} />}
      </AnalysisFrame>
      <AnalysisMethods>
        <AnalysisText>{t(result.method ? `msa.methods.${result.method}` : `msa.categories.${msaCategory(result.study)}`)} · {t(result.estimator === "averageRange" ? "msa.averageRange" : `msa.estimators.${result.estimator}`, { defaultValue: result.estimator })} · {t("msa.observations")}: {result.observations}</AnalysisText>
        {result.model && <AnalysisText>{t(result.method ? "msa.jmpModelLabel" : "msa.modelLabel")}: {t(`msa.${result.method ? "jmpModels" : "models"}.${result.model}`)}</AnalysisText>}
        {result.convergenceScore != null && <AnalysisText>{t("msa.iterations")}: {result.iterations} · {t("msa.convergence")}: {format(result.convergenceScore)}</AnalysisText>}
        {result.warnings.filter((code) => METHOD_WARNING_CODES.has(code)).map((code) =>
          <AnalysisText key={code}>{warningText(code)}</AnalysisText>)}
        {result.charts?.gauge && <AnalysisText>{t("msa.charts.subgroupAssumptions")}</AnalysisText>}
        {result.charts?.stability && <AnalysisText>{t("msa.charts.stabilityAssumptions")}</AnalysisText>}
      </AnalysisMethods>
    </AnalysisStack>
  );
}

function MsaCoreCharts({ result, preferences, preferenceSaveStatus, onRetryPreferences, onPreferencesChange }: {
  result: MsaResponse; preferences?: MsaChartPreferences;
  onPreferencesChange?: (preferences: MsaChartPreferences) => void;
  preferenceSaveStatus?: "saving" | "failed";
  onRetryPreferences?: () => void;
}) {
  const { t } = useTranslation();
  const [local, setLocal] = useState<MsaChartPreferences>(preferences ?? {});
  useEffect(() => { setLocal(preferences ?? {}); }, [preferences]);
  const prefs = local;
  const update = (patch: MsaChartPreferences) => {
    const next = { ...prefs, ...patch };
    setLocal(next);
    onPreferencesChange?.(next);
  };
  const label = (key: string) => {
    if (["repeatability", "reproducibility", "partVariation"].includes(key)) return t(`msa.sources.${key}`);
    if (key === "contributionPercent" || key === "studyPercent") return t(`msa.columns.${key}`);
    if (key.includes(":") || key === "betweenAllRaters") {
      const [base, ...suffix] = key.split(":");
      return `${t(`msa.metrics.${base}`)}${suffix.length ? ` (${suffix.join(" · ")})` : ""}`;
    }
    return t(`msa.charts.${key}`);
  };
  const chart = (role: string, title: string, option: EChartsOption) => <AnalysisGraph key={role} title={title} graphRole={`msa-${role}`}
    strategy={{ mode: "custom", render: () => <MsaChart title={title} option={option} /> }} />;
  const gauge = result.charts?.gauge;
  const histogram = result.charts?.histogram;
  const stability = result.charts?.stability;
  const sections = gauge ? ["overview", "pattern", "diagnostics"] as const : result.study === "attribute" ? ["overview", "diagnostics"] as const : ["overview"] as const;
  const section = sections.find((s) => s === prefs.section) ?? "overview";
  const percentage = prefs.percentage ?? "contributionPercent";
  const facets = [...new Set(gauge?.subgroups.map((g) => g.third).filter((v): v is string => v !== null))];
  const facet = facets.includes(prefs.facet ?? "") ? prefs.facet! : facets[0];
  const groups = gauge?.subgroups.filter((g) => !facets.length || g.third === facet) ?? [];
  const centers = gauge?.facetCenters.find((c) => c.third === (facet ?? null));
  const operators = [...new Set(result.charts?.confusion.map((c) => c.operator) ?? [])];
  const operator = operators.includes(prefs.operator ?? "") ? prefs.operator! : operators[0];
  return <AnalysisFrame title={label("coreCharts")}>
    <AnalysisStack>
      {preferenceSaveStatus === "saving" && <AnalysisText role="status">{label("savingPreferences")}</AnalysisText>}
      {preferenceSaveStatus === "failed" && <div className="analysis-msa-save-error">
        <AnalysisText role="alert">{label("preferencesSaveFailed")}</AnalysisText>
        {onRetryPreferences && <AnalysisButton onClick={onRetryPreferences}>{label("retryPreferences")}</AnalysisButton>}
      </div>}
      {sections.length > 1 && <div className="analysis-msa-controls" role="group" aria-label={label("coreCharts")}>
        {sections.map((s) => <AnalysisButton key={s} disabled={preferenceSaveStatus === "saving"} aria-pressed={section === s} onClick={() => { if (section !== s) update({ section: s }); }}>{label(s)}</AnalysisButton>)}
      </div>}
      {gauge && section === "overview" && <>
        <div className="analysis-msa-controls" role="group" aria-label={label("percentage")}>
          {(["contributionPercent", "studyPercent"] as const).map((p) => <AnalysisButton key={p} disabled={preferenceSaveStatus === "saving"} aria-pressed={percentage === p} onClick={() => { if (percentage !== p) update({ percentage: p }); }}>{label(p)}</AnalysisButton>)}
        </div>
        {chart("variation", t("msa.components"), componentOption(result, percentage, label))}
        <AnalysisText>{label("componentScope")}</AnalysisText>
      </>}
      {gauge && section !== "overview" && <>
        {facets.length > 0 && <Select disabled={preferenceSaveStatus === "saving"} label={t("msa.roles.third")} value={facet} onChange={(e) => update({ facet: e.target.value })}>
          {facets.map((f) => <option key={f} value={f}>{f}</option>)}
        </Select>}
        {section === "pattern" ? <>
          {chart("individuals-by-part", label("individualsByPart"), gaugePatternOption(groups, gauge.nestedParts, false, gauge.interactionSupported, label))}
          {chart("means-by-part", result.method === "emp" && gauge.interactionSupported ? t("msa.emp.parallelism") : label(gauge.interactionSupported ? "interaction" : "nestedMeans"), gaugePatternOption(groups, gauge.nestedParts, true, gauge.interactionSupported, label))}
          <AnalysisFrame title={label("operatorMeans")} defaultExpanded={false}>
            {chart("operator-means", label("operatorMeans"), operatorMeansOption(gauge.operatorMeans.filter((m) => !facets.length || m.third === facet), label))}
          </AnalysisFrame>
          <AnalysisText>{label(gauge.interactionSupported ? "descriptiveInteraction" : "nestedScope")}</AnalysisText>
        </> : <>
          {result.method === "emp" && <AnalysisFrame title={t("msa.diagnosticDisplay.title")} defaultExpanded={false}>
            <div className="analysis-msa-controls">
              {(Object.keys(MSA_DIAGNOSTIC_DEFAULTS) as (keyof typeof MSA_DIAGNOSTIC_DEFAULTS)[]).map((option) => <Checkbox key={option}
                checked={prefs.diagnostics?.[option] ?? MSA_DIAGNOSTIC_DEFAULTS[option]} disabled={preferenceSaveStatus === "saving"}
                onChange={(event) => update({diagnostics:{...prefs.diagnostics,[option]:event.target.checked}})}>
                {t(`msa.diagnosticDisplay.${option}`)}
              </Checkbox>)}
            </div>
          </AnalysisFrame>}
          {chart("dispersion", t(`msa.dispersion.${result.dispersion?.chartType ?? "range"}Chart`), subgroupOption(groups, result.dispersion?.chartType === "standardDeviation" ? "standardDeviation" : "range", gauge.dispersionLimits, label, centers?.dispersion, prefs.diagnostics))}
          {chart("subgroup-means", result.method === "emp" ? t("msa.emp.averageChart") : label(gauge.meanLimits ? "xbar" : "descriptiveMeans"), subgroupOption(groups, "mean", gauge.meanLimits, label, centers?.mean, prefs.diagnostics))}
          {gauge.limitsUnavailableReason && <AnalysisText role="status">{label(gauge.limitsUnavailableReason)}</AnalysisText>}
        </>}
      </>}
      {result.study === "attribute" && (section === "overview"
        ? <>{chart("agreement", t("msa.agreement"), agreementOption(result, label, (a) => a.operators?.length
          ? `${t(`msa.metrics.${a.comparison.split(":")[0]}`)} (${JSON.stringify(a.operators)})` : label(a.comparison)))}<AnalysisText>{label("agreementScope")}</AnalysisText></>
        : operators.length > 0 ? <>
          <Select disabled={preferenceSaveStatus === "saving"} label={t("msa.roles.operator")} value={operator} onChange={(e) => update({ operator: e.target.value })}>
            {operators.map((o) => <option key={o} value={o}>{o}</option>)}
          </Select>
          {chart("confusion", label("confusion"), confusionOption(result, operator, label))}
          <AnalysisText>{label("confusionScope")}</AnalysisText>
        </> : <AnalysisText role="status">{label("referenceRequired")}</AnalysisText>)}
      {result.study === "linearityBias" && <>
        {chart("bias", label("linearity"), biasOption(result, label))}
        <AnalysisText>{label("linearityScope")}</AnalysisText>
      </>}
      {histogram && <>
        {chart("distribution", label("distribution"), histogramOption(result, label))}
        <AnalysisText>{label("histogramScope")}</AnalysisText>
      </>}
      {stability && <>
        {chart("individuals", label("individuals"), stabilityOption(stability.individuals, stability.individualLimits, !!stability.limitsUnavailableReason, label))}
        {stability.movingRanges.length > 0 && chart("movingRange", label("movingRange"), stabilityOption(stability.movingRanges, stability.movingRangeLimits, false, label))}
        {stability.limitsUnavailableReason && <AnalysisText role="status">{label(stability.limitsUnavailableReason)}</AnalysisText>}
      </>}
      {!result.charts && result.study !== "linearityBias" && result.study !== "attribute" && <AnalysisText role="status">{label("payloadUnavailable")}</AnalysisText>}
    </AnalysisStack>
  </AnalysisFrame>;
}
