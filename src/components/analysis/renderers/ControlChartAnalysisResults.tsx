import { useState } from "react";
import { useTranslation } from "react-i18next";

import { AnalysisButton, AnalysisFrame, AnalysisGraph, AnalysisShell, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import { describeAnalysisDocument } from "@/components/analysis/analysisEditorRegistry";
import type { AnalysisKindViewProps } from "@/components/analysis/analysisViewRegistry";
import { useAnalysisExecution } from "@/components/analysis/useAnalysisExecution";
import { MsaChart } from "./MsaChart";
import { controlChartOption } from "./controlChartOptions";
import "@/components/controlChart/controlChart.css";

export function ControlChartAnalysisResults({ item, dataset, runtime, canEditInputs, onEditInputs }: AnalysisKindViewProps<"controlChart">) {
  const { t, i18n } = useTranslation();
  const state = useAnalysisExecution(item, dataset ?? null, runtime);
  const [details, setDetails] = useState(false);
  const f = (value: number | null) => value == null ? "—" : new Intl.NumberFormat(i18n.language, { maximumSignificantDigits: 6 }).format(value);
  return <AnalysisShell title={item.name} sourceName={dataset?.name ?? t("workspace.analysisSourceMissing")}
    summary={describeAnalysisDocument(item, dataset ?? null, t)} canEditInputs={!!canEditInputs && dataset != null} onEditInputs={onEditInputs}>
    {!dataset ? <AnalysisText role="alert">{t("workspace.analysisSourceMissing")}</AnalysisText>
      : state.status === "error" ? <AnalysisText role="alert">{state.error}</AnalysisText>
      : state.status !== "success" || state.analysisKind !== "controlChart" ? <AnalysisText role="status">{t("controlChart.running")}</AnalysisText>
      : <AnalysisStack data-control-chart-report>
        <AnalysisFrame title={t("controlChart.method")}>
          <AnalysisText>{t(`controlChart.types.${state.result.chartType}`)} · {t("msa.observations")}: {state.result.observations}</AnalysisText>
          {state.result.warnings.map((w) => <AnalysisText key={w} role="status">{t(`controlChart.warnings.${w}`)}</AnalysisText>)}
        </AnalysisFrame>
        {state.result.charts.map((chart) => {
          const title = t(`controlChart.series.${chart.code}`);
          return <AnalysisGraph key={chart.code} title={title} graphRole={chart.code} strategy={{ mode: "custom", render: () => <MsaChart
            title={title} option={controlChartOption(chart, { value: title, center: t(state.result.chartType === "run" ? "controlChart.median" : "controlChart.center"),
              lower: t("controlChart.lower"), upper: t(state.result.chartType === "cusum" ? "controlChart.decisionInterval" : "controlChart.upper"), signal: t("controlChart.signal") })} /> }} />;
        })}
        <AnalysisFrame title={t("controlChart.signals")}>
          <AnalysisTable title={t("controlChart.summary")} columns={[
            { key: "chart", label: t("controlChart.chartType"), rowHeader: true },
            { key: "points", label: t("controlChart.points"), numeric: true },
            { key: "signals", label: t("controlChart.signal"), numeric: true },
          ]} rows={state.result.charts.map((c) => ({ key: c.code, cells: [
            t(`controlChart.series.${c.code}`), c.points.length, c.points.filter((p) => p.beyondLimits).length,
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
      </AnalysisStack>}
  </AnalysisShell>;
}
