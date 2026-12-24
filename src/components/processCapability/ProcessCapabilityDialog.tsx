import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { AnalysisMethods, AnalysisText } from "@/components/analysis/presentation";
import { canAssignDistributionRole, isValidDistributionConfidenceLevel, validateDistributionRoles, type DistributionFieldInfo } from "@/components/distribution/distributionConfig";
import { Button, Field, NumberField, Select, TextField } from "@/components/ui";
import type { DistributionItem } from "@/types/distribution";
import { capabilitySpecification, createCapabilityItem } from "./processCapabilityConfig";
import "./processCapability.css";

export function ProcessCapabilityDialog({ datasetId, columns, defaultName, initialItem, editing = false, onCancel, onSubmit, onManageSpecifications }: {
  datasetId: string; columns: DistributionFieldInfo[]; defaultName: string; initialItem?: DistributionItem;
  editing?: boolean;
  onCancel: () => void; onSubmit: (item: DistributionItem) => Promise<void>;
  onManageSpecifications: (item: DistributionItem, colIndex: number) => void;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  const ref = useRef<HTMLFormElement>(null);
  const [name, setName] = useState(initialItem?.name ?? defaultName);
  const [response, setResponse] = useState(initialItem?.responses[0]?.name ?? columns.find((c) => c.field.type === "continuous")?.name ?? "");
  const [by, setBy] = useState(initialItem?.by[0]?.name ?? "");
  const [subgroup, setSubgroup] = useState(initialItem?.nestedSubgroup?.name ?? "");
  const [confidence, setConfidence] = useState<number | null>(initialItem?.analysis.confidenceLevel ?? 0.95);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const find = (name: string) => columns.find((c) => c.name === name);
  const selected = find(response);
  const byField = find(by);
  const subgroupField = find(subgroup);
  const spec = capabilitySpecification(selected);
  const rolesValid = !!selected && (!by || !!find(by)) && (!subgroup || !!find(subgroup))
    && validateDistributionRoles({
      responses: [selected.field], weight: null, frequency: null,
      by: byField ? [byField.field] : [], nestedSubgroup: subgroupField?.field ?? null,
    }, columns).ok;
  const valid = rolesValid && !!name.trim() && confidence != null && isValidDistributionConfidenceLevel(confidence);
  const draft = () => {
    if (!selected || !valid || confidence == null) throw new Error(t("processCapability.invalidInputs"));
    return createCapabilityItem({ datasetId, name, response: selected, by: byField ?? null, subgroup: subgroupField ?? null,
      confidenceLevel: confidence, columns, initial: initialItem });
  };
  useEffect(() => {
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    ref.current?.querySelector<HTMLElement>("input,select,button")?.focus();
    return () => { if (previous?.isConnected) previous.focus(); };
  }, []);
  const category = (key: "by" | "subgroup", value: string, set: (value: string) => void) => <Select label={t(`processCapability.${key}`)}
    value={value} onChange={(e) => set(e.target.value)}>
    <option value="">{t("processCapability.none")}</option>
    {columns.filter((c) => canAssignDistributionRole(key === "by" ? "by" : "nestedSubgroup", c, []) === true).map((c) =>
      <option key={c.name} value={c.name} disabled={c.name === response || c.name === (key === "by" ? subgroup : by)}>{c.name}</option>)}
  </Select>;
  return <div className="sp-dialog-overlay">
    <form ref={ref} className="sp-dialog sp-capability-dialog" role="dialog" aria-modal="true" aria-labelledby={titleId}
      onKeyDown={(e) => {
        if(e.key === "Escape" && !busy) { e.preventDefault(); e.stopPropagation(); onCancel(); }
        if(e.key === "Tab") {
          const nodes = ref.current?.querySelectorAll<HTMLElement>("input:not(:disabled),select:not(:disabled),button:not(:disabled)");
          if(!nodes?.length)return;
          if(e.shiftKey && document.activeElement === nodes[0]) { e.preventDefault(); nodes[nodes.length-1].focus(); }
          else if(!e.shiftKey && document.activeElement === nodes[nodes.length-1]) { e.preventDefault(); nodes[0].focus(); }
        }
      }}
      onSubmit={async(e) => {
        e.preventDefault();
        if(!valid || !spec.valid || busy)return;
        setBusy(true);setError(null);
        try { await onSubmit(draft()); } catch(e) { setError(e instanceof Error ? e.message : String(e)); setBusy(false); }
      }}>
      <div className="sp-dialog-title" id={titleId}>{t("processCapability.title")}</div>
      <div className="sp-dialog-body">
        <fieldset disabled={busy}>
          <Field label={t("msa.name")}><TextField value={name} onChange={(e) => setName(e.target.value)} disabled={editing} required /></Field>
          <div className="sp-capability-grid">
            <Select label={t("processCapability.response")} value={response} onChange={(e) => setResponse(e.target.value)} required>
              <option value="">{t("controlChart.selectColumn")}</option>
              {columns.filter((c) => c.field.type === "continuous").map((c) => <option key={c.name} value={c.name}>{c.name}</option>)}
            </Select>
            <NumberField label={t("distribution.confidenceInputLabel")} value={confidence ?? ""} step="any" min={0} max={1}
              onValueChange={setConfidence} error={confidence != null && isValidDistributionConfidenceLevel(confidence) ? undefined : t("distribution.confidenceInputError")} />
            {category("by", by, setBy)}
            {category("subgroup", subgroup, setSubgroup)}
          </div>
          {!rolesValid && <p role="status">{t("processCapability.invalidInputs")}</p>}
          <section aria-label={t("processCapability.specifications")} className="sp-capability-specs">
            <strong>{t("processCapability.specifications")}</strong>
            <dl>{(["lsl","target","usl"] as const).map((key) => <div key={key}><dt>{key.toUpperCase()}</dt><dd>{spec[key] ?? "—"}</dd></div>)}</dl>
            <p>{t("processCapability.sharedSpecs")}</p>
            {!spec.valid && <p role="status">{t("processCapability.invalidSpecs")}</p>}
            <Button type="button" disabled={!valid} onClick={() => {
              if (!selected || !valid)return;
              try { onManageSpecifications(draft(), selected.colIndex); } catch(e) { setError(String(e)); }
            }}>{t("processCapability.manageSpecs")}</Button>
          </section>
          <p>{t("processCapability.subgroupHint")}</p>
          <AnalysisMethods>
            <AnalysisText>{t("processCapability.assumptions")}</AnalysisText>
          </AnalysisMethods>
        </fieldset>
        {error && <p role="alert">{error}</p>}
      </div>
      <div className="sp-dialog-footer">
        <Button type="button" disabled={busy} onClick={onCancel}>{t("common.cancel")}</Button>
        <Button type="submit" variant="primary" disabled={!valid || !spec.valid || busy}>{t(busy ? "distribution.saving" : "msa.create")}</Button>
      </div>
    </form>
  </div>;
}
