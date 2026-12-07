import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { MsaEditorItem } from "@/components/analysis/adapters/msaAnalysisAdapter";
import { Button, Field, NumberField, Select, TextField } from "@/components/ui";
import { inferFieldType, type FieldRef } from "@/graphCore/types";
import { dataService } from "@/services/dataService";
import type { DatasetMeta } from "@/types/data";
import { createMsaDefinition, MSA_MODELS, MSA_STUDIES, type MsaDefinition, type MsaStudy } from "@/types/msa";
import "./msa.css";

export function MsaDialog({ dataset, defaultName, initialValue, onCancel, onSubmit }: {
  dataset: DatasetMeta; defaultName: string; initialValue?: MsaEditorItem;
  onCancel: () => void; onSubmit: (name: string, item: MsaEditorItem) => Promise<void>;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  const ref = useRef<HTMLDivElement>(null);
  const [fields, setFields] = useState<FieldRef[]>([]);
  const [definition, setDefinition] = useState<MsaDefinition | null>(initialValue ? structuredClone(initialValue.definition) : null);
  const [name,setName] = useState(defaultName);
  const [error,setError] = useState<string | null>(null);
  const [busy,setBusy] = useState(false);
  useEffect(() => {
    let active = true;
    Promise.all([dataService.getColumns(dataset.id),dataService.getColumnDisplayProps(dataset.id)]).then(([columns,props]) => {
      if (!active) return;
      const next = columns.map(([name,type],index) => {
        const role = props.find((p) => p.colIndex === index)?.extras?.role;
        return { name,type: role === "nominal" || role === "ordinal" || role === "continuous" ? role : inferFieldType(type) } as FieldRef;
      });
      setFields(next);
      if (!definition) {
        const response = next.find((f) => f.type === "continuous") ?? next[0];
        if (response) {
          const def = createMsaDefinition(response);
          if (response.type !== "continuous") def.study = "attribute";
          const categorical = next.filter((f) => f.type !== "continuous" && f.name !== response.name);
          def.roles.part = categorical[0] ?? null; def.roles.operator = categorical[1] ?? null;
          setDefinition(def);
        } else setError(t("msa.noNumericResponse"));
      }
    }).catch((e: unknown) => active && setError(String(e)));
    return () => { active = false; };
  }, [dataset.id]);
  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    ref.current?.querySelector<HTMLElement>("input,select,button")?.focus();
    return () => previous?.focus();
  }, []);
  const switchStudy = (study: MsaStudy) => {
    if (!definition) return;
    setDefinition({
      ...definition,study,
      roles: { ...definition.roles, third: study === "expanded" ? definition.roles.third : null,
        part: ["crossed","advanced","expanded","destructive","attribute"].includes(study) ? definition.roles.part : null,
        operator: ["crossed","advanced","expanded","destructive","attribute"].includes(study) ? definition.roles.operator : null,
        reference: ["linearityBias","attribute"].includes(study) ? definition.roles.reference : null,
        order: study === "stability" ? definition.roles.order : null,
        response: fields.find((f) => study === "attribute" ? f.type !== "continuous" : f.type === "continuous") ?? definition.roles.response },
      settings: { ...definition.settings, model: study === "destructive" ? "nested" : "crossed" },
    });
    setError(null);
  };
  const gauge = definition && ["crossed","advanced","expanded","destructive"].includes(definition.study);
  const roleSelect = (key: keyof MsaDefinition["roles"], numeric: boolean) => <Select key={key} label={t(`msa.roles.${key}`)} value={definition?.roles[key]?.name ?? ""}
    onChange={(e) => {
      const field = fields.find((f) => f.name === e.target.value);
      const selected = field ? { ...field,type: numeric ? field.type : field.type === "ordinal" ? "ordinal" as const : "nominal" as const } : null;
      setDefinition((d) => d && { ...d, roles: { ...d.roles,[key]: selected } });
    }}>
    <option value="">{t("msa.selectColumn")}</option>
    {fields.filter((f) => !numeric || f.type === "continuous").map((f) => <option key={f.name}>{f.name}</option>)}
  </Select>;
  const number = (key: keyof MsaDefinition["settings"], optional = false) => <NumberField key={key} label={t(`msa.settings.${key}`)}
    value={typeof definition?.settings[key] === "number" ? definition.settings[key] as number : ""}
    step="any" onValueChange={(v) => setDefinition((d) => d && { ...d,settings: { ...d.settings,[key]: v ?? (optional ? null : 0) } })} />;
  return <div className="sp-dialog-overlay">
    <div ref={ref} className="sp-dialog sp-dialog-wide sp-msa-dialog" role="dialog" aria-modal="true" aria-labelledby={titleId}
      onKeyDown={(e) => {
        if (e.key === "Escape" && !busy) { e.stopPropagation(); onCancel(); }
        if (e.key === "Tab") {
          const focusable = ref.current?.querySelectorAll<HTMLElement>('input:not(:disabled),select:not(:disabled),button:not(:disabled)');
          if (!focusable?.length) return;
          const first = focusable[0], last = focusable[focusable.length-1];
          if (e.shiftKey && document.activeElement === first) { e.preventDefault();last.focus(); }
          else if (!e.shiftKey && document.activeElement === last) {e.preventDefault();first.focus();}
        }
      }}>
      <div className="sp-dialog-title" id={titleId}>{t("msa.title")}</div>
      <div className="sp-dialog-body">
        <Field label={t("msa.name")}><TextField value={name} disabled={!!initialValue || busy} onChange={(e) => setName(e.target.value)} /></Field>
        {definition && <fieldset disabled={busy} className="sp-msa-fields">
          <Select label={t("msa.studyLabel")} value={definition.study} onChange={(e) => switchStudy(e.target.value as MsaStudy)}>
            {MSA_STUDIES.map((study) => <option value={study} key={study}>{t(`msa.studies.${study}`)}</option>)}
          </Select>
          <div className="sp-msa-grid">
            {roleSelect("response",definition.study !== "attribute")}
            {(gauge || definition.study === "attribute") && <>{roleSelect("part",false)}{roleSelect("operator",false)}</>}
            {definition.study === "expanded" && roleSelect("third",false)}
            {["linearityBias","attribute"].includes(definition.study) && roleSelect("reference",definition.study === "linearityBias")}
            {definition.study === "stability" && roleSelect("order",true)}
          </div>
          {gauge && <div className="sp-msa-grid">
            <Select label={t("msa.modelLabel")} value={definition.settings.model} disabled={definition.study === "crossed" || definition.study === "destructive"}
              onChange={(e) => setDefinition({ ...definition,settings: { ...definition.settings,model: e.target.value as MsaDefinition["settings"]["model"] } })}>
              {MSA_MODELS.filter((m) => definition.study === "expanded" || !["crossedThenNested","nestedThenCrossed"].includes(m)).map((m) => <option key={m} value={m}>{t(`msa.models.${m}`)}</option>)}
            </Select>
            <Select label={t("msa.estimator")} value={definition.settings.estimator} onChange={(e) => setDefinition({ ...definition,settings: { ...definition.settings,estimator: e.target.value as "reml" | "ems" } })}>
              <option value="reml">{t("msa.reml")}</option><option value="ems">{t("msa.ems")}</option>
            </Select>
          </div>}
          {gauge && <fieldset className="sp-msa-dispersion">
            <legend>{t("msa.dispersion.type")}</legend>
            {(["range", "standardDeviation"] as const).map((value) => <label key={value}>
              <input type="radio" name={`${titleId}-dispersion`} value={value}
                checked={(definition.settings.chartDispersionType ?? "range") === value}
                onChange={() => setDefinition({ ...definition, settings: { ...definition.settings, chartDispersionType: value } })} />
              {t(`msa.dispersion.${value}`)}
            </label>)}
            <p className="sp-msa-note">{t("msa.dispersion.hint")}</p>
          </fieldset>}
          <div className="sp-msa-grid">
            {number("confidenceLevel")}{number("sigmaMultiplier")}{number("tolerance",true)}
            {definition.study === "typeI" && <>{number("referenceValue",true)}{number("tolerancePortion")}</>}
            {(gauge || definition.study === "linearityBias") && number("historicalSigma",true)}
            {gauge && <>{number("maxIterations")}{number("convergenceLimit")}</>}
            <Select label={t("msa.settings.missingPolicy")} value={definition.settings.missingPolicy} onChange={(e) => setDefinition({ ...definition,settings: { ...definition.settings,missingPolicy:e.target.value as "exclude" | "error" } })}>
              <option value="exclude">{t("msa.exclude")}</option><option value="error">{t("msa.reject")}</option>
            </Select>
          </div>
          <p className="sp-msa-note">{t("msa.explicitSettings")}</p>
          {gauge && <p className="sp-msa-note">{t("msa.factorOrder")}</p>}
        </fieldset>}
        {error && <p role="alert">{error}</p>}
      </div>
      <div className="sp-dialog-footer">
        <Button disabled={busy} onClick={onCancel}>{t("common.cancel")}</Button>
        <Button variant="primary" disabled={busy || !definition || !name.trim()} onClick={async () => {
          if (!definition) return;
          setBusy(true);setError(null);
          try { await onSubmit(name,{sourceDatasetId:dataset.id,definition}); }
          catch(e) {setError(String(e));setBusy(false);}
        }}>{busy ? t("msa.running") : t("msa.create")}</Button>
      </div>
    </div>
  </div>;
}
