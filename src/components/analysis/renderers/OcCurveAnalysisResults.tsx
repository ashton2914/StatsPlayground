import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { describeAnalysisDocument } from "@/components/analysis/analysisEditorRegistry";
import type { AnalysisKindViewProps } from "@/components/analysis/analysisViewRegistry";
import { AnalysisButton, AnalysisFrame, AnalysisGraph, AnalysisMethods, AnalysisShell, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import { useAnalysisExecution } from "@/components/analysis/useAnalysisExecution";
import { ocCurveService } from "@/services/ocCurveService";
import type { OcCurvePoint } from "@/types/ocCurve";
import { MsaChart } from "./MsaChart";
import { formatOcProbability, formatOcQuality, ocCurveOption, ocPlanColors } from "./ocCurveOptions";
import "@/components/ocCurve/ocCurve.css";

export function OcCurveAnalysisResults({ item, dataset, runtime, canEditInputs, onEditInputs, embedded = false }:
  AnalysisKindViewProps<"ocCurve"> & { embedded?: boolean }) {
  const { t, i18n } = useTranslation();
  const colorKey = JSON.stringify([item.id, ...item.definition.plans.map((plan) => plan.id).sort()]);
  const [colorState, setColorState] = useState(() => ({
    key: colorKey, documentId: item.id, colors: ocPlanColors(item.definition.plans),
  }));
  let colors = colorState.colors;
  if (colorState.key !== colorKey) {
    colors = ocPlanColors(item.definition.plans, colorState.documentId === item.id ? colorState.colors : undefined);
    setColorState({ key: colorKey, documentId: item.id, colors });
  }
  const [attempt, setAttempt] = useState(0);
  const dependencies = useMemo(() => ({ ...runtime,
    runOcCurve: (request: Parameters<typeof ocCurveService.run>[0]) => (runtime?.runOcCurve ?? ocCurveService.run)(request),
  }), [runtime, attempt]);
  const state = useAnalysisExecution(item, dataset, dependencies);
  const result = state.status === "success" && state.analysisKind === "ocCurve" ? state.result.result : null;
  const names = new Map(item.definition.plans.map((p) => [p.id, p.name]));
  const ids = (values: string[]) => values.length ? values.map((id) => names.get(id) ?? id).join(", ") : t("ocCurve.none");
  const probability = (p: Parameters<typeof formatOcProbability>[0]) => formatOcProbability(p, i18n.language, t("ocCurve.underflow"));
  const quality = (p: OcCurvePoint) => formatOcQuality(p, item.definition, i18n.language);
  const outcome = (value: boolean | null) => t(value === null ? "ocCurve.notEvaluated" : value ? "ocCurve.met" : "ocCurve.notMet");
  const outside = (p: OcCurvePoint) => p.fractionNonconforming * 100 < item.definition.plotRange.lowerPercent
    || p.fractionNonconforming * 100 > item.definition.plotRange.upperPercent;
  const planLabel = (id: string) => <><span className="sp-oc-swatch" style={{ backgroundColor: colors.get(id) }} aria-hidden />{names.get(id) ?? id}</>;
  const content = !dataset ? <AnalysisText role="alert">{t("workspace.analysisSourceMissing")}</AnalysisText>
      : state.status === "error" ? <AnalysisFrame title={t("ocCurve.title")}>
        <AnalysisText role="alert">{state.error}</AnalysisText>
        <AnalysisButton onClick={() => setAttempt((value) => value + 1)}>{t("ocCurve.retry")}</AnalysisButton>
      </AnalysisFrame>
      : !result ? <AnalysisText role="status">{t("ocCurve.running")}</AnalysisText>
      : <AnalysisStack data-oc-curve-report>
        <AnalysisFrame title={t("ocCurve.interpretation")}>
          <AnalysisText>{t("ocCurve.leastInspection", { plans: ids(result.comparison.leastInspectionPlanIds) })}</AnalysisText>
          {!item.definition.riskPoints ? <AnalysisText>{t("ocCurve.risksNotSet")}</AnalysisText> : <>
            <AnalysisText>{t("ocCurve.lowestAlpha", { plans: ids(result.comparison.lowestProducerRiskPlanIds) })}</AnalysisText>
            <AnalysisText>{t("ocCurve.lowestBeta", { plans: ids(result.comparison.lowestConsumerRiskPlanIds) })}</AnalysisText>
            {result.comparison.inspectionProtectionTradeoff && <AnalysisText>{t("ocCurve.inspectionTradeoff")}</AnalysisText>}
            {result.comparison.producerConsumerTradeoff && <AnalysisText>{t("ocCurve.riskTradeoff")}</AnalysisText>}
            {!result.comparison.inspectionProtectionTradeoff && !result.comparison.producerConsumerTradeoff
              && <AnalysisText>{t("ocCurve.noTradeoff")}</AnalysisText>}
            <AnalysisText>{t("ocCurve.selectedOnly")}</AnalysisText>
          </>}
          <AnalysisText>{result.comparison.plansMeetingTargets === null ? t("ocCurve.targetsNotSet")
            : t("ocCurve.meetingTargets", { plans: ids(result.comparison.plansMeetingTargets) })}</AnalysisText>
          <AnalysisText>{t("ocCurve.compliance")}</AnalysisText>
        </AnalysisFrame>
        <AnalysisGraph title={t("ocCurve.chart")} graphRole="ocCurve" strategy={{ mode: "custom", render: () =>
          <MsaChart title={t("ocCurve.chart")} option={ocCurveOption(result, item.definition, {
            x: t("ocCurve.xLabel"), y: t("ocCurve.yLabel"), underflow: t("ocCurve.underflow"),
          }, i18n.language, colors)} /> }} />
        {item.definition.model.type === "hypergeometric" && <AnalysisText>{t("ocCurve.finiteGridHelp")}</AnalysisText>}
        <AnalysisFrame title={t("ocCurve.summary")}>
          <AnalysisTable title={t("ocCurve.summary")} ariaLabel={t("ocCurve.summary")} framed={false} width="wide"
            columns={[
              { key: "plan", label: t("ocCurve.plan"), rowHeader: true },
              { key: "n", label: t("ocCurve.n"), numeric: true },
              { key: "ac", label: t("ocCurve.ac"), numeric: true },
              { key: "re", label: t("ocCurve.re"), numeric: true },
              ...result.plans[0].evaluations.map((p, index) => ({ key: `evaluation-${index}`,
                label: `${t("ocCurve.acceptance")} @ ${quality(p)}`, numeric: true })),
              { key: "alpha", label: t("ocCurve.alpha"), numeric: true },
              { key: "beta", label: t("ocCurve.beta"), numeric: true },
              { key: "targets", label: t("ocCurve.targets") },
            ]} rows={result.plans.map((p) => ({
              key: p.planId, cells: [planLabel(p.planId), p.sampleSize, p.acceptanceNumber, p.rejectionNumber,
                ...p.evaluations.map((point) => probability(point.acceptance)),
                p.risks ? probability(p.risks.alpha) : t("ocCurve.notEvaluated"),
                p.risks ? probability(p.risks.beta) : t("ocCurve.notEvaluated"),
                outcome(p.risks?.meetsTargets ?? null)],
            }))} />
          {result.plans.filter((p) => p.acceptanceNumber === p.sampleSize).map((p) =>
            <AnalysisText key={p.planId}>{names.get(p.planId)}: {t("ocCurve.alwaysAccept")}</AnalysisText>)}
        </AnalysisFrame>
        {item.definition.riskPoints && <AnalysisFrame title={t("ocCurve.risks")}>
          <AnalysisText>{t("ocCurve.riskHelp")}</AnalysisText>
          <AnalysisTable title={t("ocCurve.risks")} ariaLabel={t("ocCurve.risks")} framed={false} width="wide"
            columns={[
              { key: "plan", label: t("ocCurve.plan"), rowHeader: true },
              { key: "aql", label: "AQL" }, { key: "ltpd", label: "LTPD" },
              { key: "alphaTarget", label: t("ocCurve.alphaTarget") }, { key: "alphaMet", label: t("ocCurve.alpha") },
              { key: "betaTarget", label: t("ocCurve.betaTarget") }, { key: "betaMet", label: t("ocCurve.beta") },
            ]} rows={result.plans.flatMap((p) => !p.risks ? [] : [{
              key: p.planId, cells: [planLabel(p.planId),
                `${quality(p.risks.aql)}${outside(p.risks.aql) ? ` (${t("ocCurve.outsidePlot")})` : ""}`,
                `${quality(p.risks.ltpd)}${outside(p.risks.ltpd) ? ` (${t("ocCurve.outsidePlot")})` : ""}`,
                item.definition.riskPoints?.alphaTarget == null ? t("ocCurve.notEvaluated")
                  : new Intl.NumberFormat(i18n.language, { style: "percent", maximumSignificantDigits: 8 }).format(item.definition.riskPoints.alphaTarget),
                `${probability(p.risks.alpha)} (${outcome(p.risks.alphaMeetsTarget)})`,
                item.definition.riskPoints?.betaTarget == null ? t("ocCurve.notEvaluated")
                  : new Intl.NumberFormat(i18n.language, { style: "percent", maximumSignificantDigits: 8 }).format(item.definition.riskPoints.betaTarget),
                `${probability(p.risks.beta)} (${outcome(p.risks.betaMeetsTarget)})`],
            }])} />
        </AnalysisFrame>}
        <AnalysisFrame title={t("ocCurve.evaluations")}>
          {!item.definition.evaluationPoints.length ? <AnalysisText>{t("ocCurve.evaluationHelp")}</AnalysisText>
            : <AnalysisTable title={t("ocCurve.evaluations")} ariaLabel={t("ocCurve.evaluations")} framed={false} width="wide"
              columns={[
                { key: "plan", label: t("ocCurve.plan"), rowHeader: true }, { key: "quality", label: t("ocCurve.quality") },
                { key: "acceptance", label: t("ocCurve.acceptance"), numeric: true },
                { key: "rejection", label: t("ocCurve.rejection"), numeric: true },
              ]} rows={result.plans.flatMap((p) => p.evaluations.map((point, index) => ({
                key: `${p.planId}-${index}`, cells: [planLabel(p.planId),
                  `${quality(point)}${outside(point) ? ` (${t("ocCurve.outsidePlot")})` : ""}`,
                  probability(point.acceptance), probability(point.rejection)],
              })))} />}
        </AnalysisFrame>
        <AnalysisMethods>
          <AnalysisText>{t("ocCurve.model")}: {t(`ocCurve.models.${item.definition.model.type}`)}</AnalysisText>
          <AnalysisText>{t(item.definition.model.type === "binomial" ? "ocCurve.binomialHelp" : "ocCurve.hypergeometricHelp")}</AnalysisText>
          {item.definition.model.type === "hypergeometric" && <AnalysisText>
            {t("ocCurve.lotSize")}: {new Intl.NumberFormat(i18n.language).format(item.definition.model.lotSize)}
          </AnalysisText>}
          <AnalysisText>{t("ocCurve.unitsHelp")}</AnalysisText>
          <AnalysisText>{t("ocCurve.context")}</AnalysisText>
        </AnalysisMethods>
      </AnalysisStack>;
  if (embedded) return <AnalysisFrame title={item.name}><AnalysisText>
    {dataset?.name ?? t("workspace.analysisSourceMissing")}
  </AnalysisText>{content}</AnalysisFrame>;
  return <AnalysisShell title={item.name} sourceName={dataset?.name ?? t("workspace.analysisSourceMissing")}
    summary={describeAnalysisDocument(item, dataset ?? null, t)}
    canEditInputs={!!canEditInputs && dataset != null} onEditInputs={onEditInputs}>{content}</AnalysisShell>;
}
