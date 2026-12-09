import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { ControlChartEditorItem } from "@/components/analysis/adapters/controlChartAnalysisAdapter";
import { Button, Field, NumberField, Select, TextField } from "@/components/ui";
import { inferFieldType, type FieldRef } from "@/graphCore/types";
import { dataService } from "@/services/dataService";
import type { DatasetMeta } from "@/types/data";
import { CONTROL_CHART_TYPES, createControlChartDefinition, isValidControlChartMemory, type ControlChartDefinition, type ControlChartType } from "@/types/controlChart";
import "./controlChart.css";

export function ControlChartDialog({ dataset, defaultName, initialValue, onCancel, onSubmit }: {
  dataset: DatasetMeta; defaultName: string; initialValue?: ControlChartEditorItem;
  onCancel: () => void; onSubmit: (name: string, item: ControlChartEditorItem) => Promise<void>;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  const ref = useRef<HTMLFormElement>(null);
  const [fields, setFields] = useState<FieldRef[]>([]);
  const [definition, setDefinition] = useState<ControlChartDefinition | null>(initialValue ? structuredClone(initialValue.definition) : null);
  const [name, setName] = useState(defaultName);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    void Promise.all([dataService.getColumns(dataset.id), dataService.getColumnDisplayProps(dataset.id)]).then(([columns, props]) => {
      if (!active) return;
      const next = columns.map(([name, type], index): FieldRef => {
        const role = props.find((p) => p.colIndex === index)?.extras?.role;
        return { name, type: role === "nominal" || role === "ordinal" || role === "continuous" ? role : inferFieldType(type) };
      });
      setFields(next);
      if (!initialValue) {
        const response = next.find((f) => f.type === "continuous");
        if (response) setDefinition(createControlChartDefinition(response));
        else setError(t("controlChart.noNumeric"));
      }
    }).catch((e: unknown) => { if (active) setError(String(e)); });
    return () => { active = false; };
  }, [dataset.id]);
  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    ref.current?.querySelector<HTMLElement>("input:not(:disabled),select:not(:disabled),button:not(:disabled)")?.focus();
    return () => previous?.focus();
  }, []);
  const grouped = definition && ["xbarR", "xbarS"].includes(definition.chartType);
  const denominator = definition && ["p", "np", "u"].includes(definition.chartType);
  const memory = definition?.memory;
  const chooseRole = (key: "response" | "subgroup" | "order" | "sampleSizeColumn", required = false) => (
    <Select key={key} label={t(`controlChart.${key}`)} value={definition?.[key]?.name ?? ""} required={required}
      onChange={(e) => {
        const field = fields.find((f) => f.name === e.target.value) ?? null;
        setDefinition((d) => d && { ...d, [key]: field && key === "subgroup" ? { ...field, type: "nominal" } : field });
      }}>
      {!required && <option value="">{t(key === "order" ? "controlChart.rowOrder" : key === "sampleSizeColumn" ? "controlChart.useConstant" : "controlChart.selectColumn")}</option>}
      {fields.filter((f) => key === "subgroup" || f.type === "continuous").map((f) => (
        <option key={f.name} value={f.name} disabled={!!definition && (["response", "subgroup", "order", "sampleSizeColumn"] as const)
          .some((role) => role !== key && definition[role]?.name === f.name)}>{f.name}</option>
      ))}
    </Select>
  );
  return <div className="sp-dialog-overlay">
    <form ref={ref} className="sp-dialog sp-control-chart-dialog" role="dialog" aria-modal="true" aria-labelledby={titleId}
      onKeyDown={(e) => {
        if (e.key === "Escape" && !busy) { e.stopPropagation(); onCancel(); }
        if (e.key === "Tab") {
          const nodes = ref.current?.querySelectorAll<HTMLElement>("input:not(:disabled),select:not(:disabled),button:not(:disabled)");
          if (!nodes?.length) return;
          if (e.shiftKey && document.activeElement === nodes[0]) { e.preventDefault(); nodes[nodes.length-1].focus(); }
          else if (!e.shiftKey && document.activeElement === nodes[nodes.length-1]) { e.preventDefault(); nodes[0].focus(); }
        }
      }} onSubmit={async (e) => {
        e.preventDefault();
        if (!definition || busy) return;
        if (!isValidControlChartMemory(definition)) { setError(t("controlChart.invalidMemory")); return; }
        setBusy(true); setError(null);
        try { await onSubmit(name.trim(), { sourceDatasetId: dataset.id, definition }); }
        catch (e) { setError(String(e)); setBusy(false); }
      }}>
      <div className="sp-dialog-title" id={titleId}>{t("controlChart.title")}</div>
      <div className="sp-dialog-body">
        <Field label={t("msa.name")}><TextField value={name} onChange={(e) => setName(e.target.value)} disabled={!!initialValue || busy} required /></Field>
        {definition && <fieldset disabled={busy} className="sp-control-chart-fields">
          <Select label={t("controlChart.chartType")} value={definition.chartType} onChange={(e) => {
            const chartType = e.target.value as ControlChartType;
            const baseline = { targetMean: memory?.targetMean ?? NaN, sigma: memory?.sigma ?? NaN };
            setDefinition({ ...definition, chartType,
              memory: chartType === "ewma" ? { ...baseline, method: "ewma", lambda: 0.2, limitMultiplier: 3 }
                : chartType === "cusum" ? { ...baseline, method: "cusum", referenceValue: 0.5, decisionInterval: 5 } : undefined,
              subgroup: ["xbarR", "xbarS"].includes(chartType) ? definition.subgroup : null,
              sampleSizeColumn: ["p", "np", "u"].includes(chartType) ? definition.sampleSizeColumn : null });
          }}>{CONTROL_CHART_TYPES.map((type) => <option key={type} value={type}>{t(`controlChart.types.${type}`)}</option>)}</Select>
          <div className="sp-control-chart-grid">
            {chooseRole("response", true)}
            {grouped && chooseRole("subgroup")}
            {chooseRole("order")}
            {denominator && chooseRole("sampleSizeColumn")}
            {denominator && !definition.sampleSizeColumn && <NumberField label={t("controlChart.sampleSize")} value={definition.sampleSize} min={Number.MIN_VALUE}
              step={definition.chartType === "u" ? "any" : 1} required onValueChange={(v) => setDefinition({ ...definition, sampleSize: v ?? 0 })} />}
            {memory && <>
              <NumberField label={t("controlChart.targetMean")} value={Number.isFinite(memory.targetMean) ? memory.targetMean : ""} step="any" required
                onValueChange={(v) => setDefinition({ ...definition, memory: { ...memory, targetMean: v ?? NaN } })} />
              <NumberField label={t("controlChart.historicalSigma")} value={Number.isFinite(memory.sigma) ? memory.sigma : ""} min={Number.MIN_VALUE} step="any" required
                onValueChange={(v) => setDefinition({ ...definition, memory: { ...memory, sigma: v ?? NaN } })} />
              {memory.method === "ewma" ? <>
                <NumberField label={t("controlChart.lambda")} value={Number.isFinite(memory.lambda) ? memory.lambda : ""} min={Number.MIN_VALUE} max={1} step="any" required
                  onValueChange={(v) => setDefinition({ ...definition, memory: { ...memory, lambda: v ?? NaN } })} />
                <NumberField label={t("controlChart.limitMultiplier")} value={Number.isFinite(memory.limitMultiplier) ? memory.limitMultiplier : ""} min={Number.MIN_VALUE} step="any" required
                  onValueChange={(v) => setDefinition({ ...definition, memory: { ...memory, limitMultiplier: v ?? NaN } })} />
              </> : <>
                <NumberField label={t("controlChart.referenceValue")} value={Number.isFinite(memory.referenceValue) ? memory.referenceValue : ""} min={Number.MIN_VALUE} step="any" required
                  onValueChange={(v) => setDefinition({ ...definition, memory: { ...memory, referenceValue: v ?? NaN } })} />
                <NumberField label={t("controlChart.decisionInterval")} value={Number.isFinite(memory.decisionInterval) ? memory.decisionInterval : ""} min={Number.MIN_VALUE} step="any" required
                  onValueChange={(v) => setDefinition({ ...definition, memory: { ...memory, decisionInterval: v ?? NaN } })} />
              </>}
            </>}
          </div>
          {memory && <p>{t(`controlChart.hints.${memory.method}`)}</p>}
          <p>{t(`controlChart.hints.${grouped ? "subgroups" : definition.chartType === "np" ? "np" : definition.chartType === "p" ? "p" : definition.chartType === "u" ? "u" : definition.chartType === "c" ? "c" : "ordered"}`)}</p>
        </fieldset>}
        <p>{t("controlChart.missingPolicy")}</p>
        {error && <p role="alert">{error}</p>}
      </div>
      <div className="sp-dialog-footer">
        <Button type="button" onClick={onCancel} disabled={busy}>{t("common.cancel")}</Button>
        <Button type="submit" variant="primary" disabled={busy || !definition || !name.trim() || !!definition && !isValidControlChartMemory(definition) || !!grouped && !definition.subgroup
          || !!denominator && !definition.sampleSizeColumn && definition.sampleSize <= 0}>{t(busy ? "controlChart.running" : "msa.create")}</Button>
      </div>
    </form>
  </div>;
}
