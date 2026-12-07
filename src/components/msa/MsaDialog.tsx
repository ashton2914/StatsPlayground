import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { MsaEditorItem } from "@/components/analysis/adapters/msaAnalysisAdapter";
import { Button, Field, NumberField, Select, TextField } from "@/components/ui";
import { inferFieldType, type FieldRef } from "@/graphCore/types";
import { dataService } from "@/services/dataService";
import type { DatasetMeta } from "@/types/data";
import { createMsaDefinition, MSA_CATEGORIES, MSA_MODELS, msaCategory, msaEmsApplicable, withMsaDispersion, type MsaCategory, type MsaDefinition, type MsaModel, type MsaStudy } from "@/types/msa";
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
  const switchStudy = (category: MsaCategory) => {
    if (!definition) return;
    const study = category === "grr" ? "crossed" : category;
    setDefinition({
      ...definition,study,
      roles: { ...definition.roles, third: null,
        part: ["crossed","advanced","expanded","destructive","attribute"].includes(study) ? definition.roles.part : null,
        operator: ["crossed","advanced","expanded","destructive","attribute"].includes(study) ? definition.roles.operator : null,
        reference: ["linearityBias","attribute"].includes(study) ? definition.roles.reference : null,
        order: study === "stability" ? definition.roles.order : null,
        response: fields.find((f) => study === "attribute" ? f.type !== "continuous" : f.type === "continuous") ?? definition.roles.response },
      settings: { ...definition.settings, calculationMode: "dispersionMethodV1",
        chartDispersionType: "standardDeviation", estimator: "reml",
        model: study === "destructive" ? "nested" : "crossed" },
    });
    setError(null);
  };
  const gauge = definition && ["crossed","advanced","expanded","destructive"].includes(definition.study);
  const legacy = definition?.settings.calculationMode == null;
  const range = gauge && !legacy && definition.settings.chartDispersionType === "range";
  const invalidRange = range && (definition.study === "expanded" || definition.study === "destructive"
    || definition.settings.model !== "crossed" || definition.roles.third != null);
  const category = definition && msaCategory(definition.study);
  const switchModel = (model: MsaModel, study?: MsaStudy) => {
    if (!definition) return;
    const threeOnly = ["crossedThenNested", "nestedThenCrossed"].includes(model);
    const nextStudy = study ?? (threeOnly || definition.study === "expanded" ? "expanded"
      : definition.study === "destructive" ? "destructive" : model === "crossed" ? definition.study : "advanced");
    const next: MsaDefinition = {
      ...definition, study: nextStudy,
      roles: { ...definition.roles, third: nextStudy === "expanded" ? definition.roles.third : null },
      settings: { ...definition.settings, model, calculationMode: "dispersionMethodV1",
        chartDispersionType: "standardDeviation", estimator: definition.settings.estimator === "averageRange" ? "reml" : definition.settings.estimator },
    };
    if (!msaEmsApplicable(next)) next.settings.estimator = "reml";
    setDefinition(next);
  };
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
          <Select label={t("msa.studyLabel")} value={category!} onChange={(e) => switchStudy(e.target.value as MsaCategory)}>
            {MSA_CATEGORIES.map((study) => <option value={study} key={study}>{t(`msa.categories.${study}`)}</option>)}
          </Select>
          {gauge && <>
            {legacy && <p className="sp-msa-note" role="status">{t("msa.legacyWorkflow")}</p>}
            <Select label={t("msa.dispersion.type")} value={definition.settings.chartDispersionType ?? "range"}
              onChange={(e) => setDefinition(withMsaDispersion(definition, e.target.value as "range" | "standardDeviation"))}>
              {category === "grr" || legacy ? <option value="range">{t("msa.dispersion.range")}</option> : null}
              <option value="standardDeviation">{t("msa.dispersion.standardDeviation")}</option>
            </Select>
            <p className="sp-msa-note">{t(category === "destructive" ? "msa.nestedSdOnly" : legacy ? "msa.dispersion.hint" : "msa.methodCoupling")}</p>
            {legacy && <Button onClick={() => setDefinition(withMsaDispersion(definition,
              category === "destructive" ? "standardDeviation" : definition.settings.chartDispersionType ?? "range"))}>{t("msa.adoptWorkflow")}</Button>}
            {range ? <p className="sp-msa-note" role={invalidRange ? "alert" : "status"}>{t(invalidRange ? "msa.rangeRequiresBalancedCrossed" : "msa.rangeDesign")}</p> : <div className="sp-msa-grid">
              {category === "grr" && <Select label={t("msa.designLabel")} value={definition.study}
                onChange={(e) => switchModel(e.target.value === "crossed"
                  || e.target.value !== "expanded" && ["crossedThenNested", "nestedThenCrossed"].includes(definition.settings.model) ? "crossed" : definition.settings.model,
                  e.target.value as MsaStudy)}>
                {(["crossed", "advanced", "expanded"] as const).map((study) => <option value={study} key={study}>{t(`msa.studies.${study}`)}</option>)}
              </Select>}
              <Select label={t("msa.modelLabel")} value={definition.settings.model}
                onChange={(e) => switchModel(e.target.value as MsaModel)}>
                {MSA_MODELS.filter((model) => category !== "destructive" || model === "nested").map((model) =>
                  <option value={model} key={model}>{t(`msa.models.${model}`)}{["crossedThenNested","nestedThenCrossed"].includes(model) ? ` (${t("msa.threeFactorsOnly")})` : ""}</option>)}
              </Select>
              <Select label={t("msa.estimator")} value={definition.settings.estimator}
                onChange={(e) => setDefinition({ ...definition, settings: { ...definition.settings,
                  calculationMode: "dispersionMethodV1", chartDispersionType: "standardDeviation",
                  estimator: e.target.value as "reml" | "ems" } })}>
                <option value="reml">{t("msa.reml")}</option>
                {msaEmsApplicable(definition) && <option value="ems">{t("msa.anovaEms")}</option>}
              </Select>
            </div>}
          </>}
          <div className="sp-msa-grid">
            {roleSelect("response",definition.study !== "attribute")}
            {(gauge || definition.study === "attribute") && <>{roleSelect("part",false)}{roleSelect("operator",false)}</>}
            {definition.study === "expanded" && roleSelect("third",false)}
            {["linearityBias","attribute"].includes(definition.study) && roleSelect("reference",definition.study === "linearityBias")}
            {definition.study === "stability" && roleSelect("order",true)}
          </div>
          <div className="sp-msa-grid">
            {number("confidenceLevel")}{number("sigmaMultiplier")}{number("tolerance",true)}
            {definition.study === "typeI" && <>{number("referenceValue",true)}{number("tolerancePortion")}</>}
            {(gauge || definition.study === "linearityBias") && number("historicalSigma",true)}
            {gauge && definition.settings.estimator === "reml" && <>{number("maxIterations")}{number("convergenceLimit")}</>}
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
        <Button variant="primary" disabled={busy || !definition || !name.trim() || !!invalidRange || definition.study === "expanded" && !definition.roles.third} onClick={async () => {
          if (!definition) return;
          setBusy(true);setError(null);
          try { await onSubmit(name,{sourceDatasetId:dataset.id,definition}); }
          catch(e) {setError(String(e));setBusy(false);}
        }}>{busy ? t("msa.running") : t("msa.create")}</Button>
      </div>
    </div>
  </div>;
}
