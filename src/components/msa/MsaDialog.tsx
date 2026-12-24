import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { formatCommandError } from "@/applicationCommands/runtime";
import type { MsaEditorItem } from "@/components/analysis/adapters/msaAnalysisAdapter";
import { Button, Checkbox, Field, NumberField, Select, TextField } from "@/components/ui";
import { inferFieldType, type FieldRef } from "@/graphCore/types";
import { dataService } from "@/services/dataService";
import type { DatasetMeta } from "@/types/data";
import { MSA_EMP_REPORT_DEFAULTS, type MsaEmpReportSettings } from "@/types/msaEmp";
import { createMsaDefinition, hasDistinctMsaRoles, MSA_METHODS, MSA_MODELS, MSA_TYPE_I_CRITERIA, msaCategory, msaEmsApplicable, msaMethod, msaToleranceError, withMsaDispersion, withMsaMethod, type MsaCategory, type MsaDefinition, type MsaLauncher, type MsaMethod, type MsaModel } from "@/types/msa";
import "./msa.css";

const OTHER_STUDIES = ["attribute", "linearityBias", "stability", "destructive"] as const;

export function MsaDialog({ dataset, defaultName, initialValue, launcher = initialValue?.launcher ?? "msa", onCancel, onSubmit }: {
  dataset: DatasetMeta; defaultName: string; initialValue?: MsaEditorItem;
  launcher?: MsaLauncher;
  onCancel: () => void; onSubmit: (name: string, item: MsaEditorItem) => Promise<void>;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  const ref = useRef<HTMLDivElement>(null);
  const [fields, setFields] = useState<FieldRef[]>([]);
  const [definition, setDefinition] = useState<MsaDefinition | null>(initialValue ? structuredClone(initialValue.definition) : null);
  const [name, setName] = useState(defaultName);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const variability = launcher === "variabilityGauge"
    && (!definition || definition.study === "attribute" || msaMethod(definition) === "grr");
  useEffect(() => {
    let active = true;
    Promise.all([dataService.getColumns(dataset.id), dataService.getColumnDisplayProps(dataset.id)]).then(([columns, props]) => {
      if (!active) return;
      const next = columns.map(([name, type], index) => {
        const role = props.find((p) => p.colIndex === index)?.extras?.role;
        return { name, type: role === "nominal" || role === "ordinal" || role === "continuous" ? role : inferFieldType(type) } as FieldRef;
      });
      setFields(next);
      if (!initialValue) {
        const response = next.find((f) => f.type === "continuous") ?? next[0];
        if (!response) { setError(t("msa.noNumericResponse")); return; }
        let def = createMsaDefinition(response);
        const categorical = next.filter((f) => f.type !== "continuous" && f.name !== response.name);
        def.roles.part = categorical[0] ?? null;
        def.roles.operator = categorical[1] ?? null;
        if (response.type !== "continuous") def.study = "attribute";
        else {
          def = withMsaMethod(def, variability ? "grr" : "emp");
          def.settings.chartDispersionType = "range";
        }
        setDefinition(def);
      }
    }).catch((e: unknown) => active && setError(String(e)));
    return () => { active = false; };
  }, [dataset.id, launcher]);
  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    ref.current?.querySelector<HTMLElement>("input,select,button")?.focus();
    return () => previous?.focus();
  }, []);
  const method = definition && msaMethod(definition);
  const gauge = !!definition && ["crossed", "advanced", "expanded", "destructive"].includes(definition.study);
  const other = !!definition && method == null;
  const legacy = !!method && definition?.settings.calculationMode !== "jmpMethodV1";
  const threeOnly = !!definition && ["crossedThenNested", "nestedThenCrossed"].includes(definition.settings.model);
  const switchMethod = (value: MsaMethod) => {
    if (!definition) return;
    const next = withMsaMethod(definition, value);
    const response = fields.find((f) => f.type === "continuous");
    if (response && next.roles.response.type !== "continuous") next.roles.response = response;
    const categories = fields.filter((f) => f.type !== "continuous" && f.name !== next.roles.response.name);
    if (value !== "typeI") {
      next.roles.part ??= categories[0] ?? null;
      next.roles.operator ??= categories.find((f) => f.name !== next.roles.part?.name) ?? null;
    }
    setDefinition(next);
    setError(null);
  };
  const switchStudy = (category: MsaCategory) => {
    if (!definition) return;
    let response = fields.find((f) => category === "attribute"
      ? f.type !== "continuous" && f.name !== definition.roles.part?.name && f.name !== definition.roles.operator?.name
      : f.type === "continuous") ?? definition.roles.response;
    if (category === "attribute" && response.type === "continuous") response = { ...response, type: "nominal" };
    const next = {
      ...definition, study: category as MsaDefinition["study"],
      roles: {
        ...definition.roles, third: null,
        part: ["destructive", "attribute"].includes(category) ? definition.roles.part : null,
        operator: ["destructive", "attribute"].includes(category) ? definition.roles.operator : null,
        reference: ["linearityBias", "attribute"].includes(category) ? definition.roles.reference : null,
        order: category === "stability" ? definition.roles.order : null,
        response,
      },
      settings: {
        ...definition.settings, calculationMode: "dispersionMethodV1" as const,
        chartDispersionType: "standardDeviation" as const, estimator: "reml" as const,
        model: category === "destructive" ? "nested" as const : "crossed" as const,
      },
    };
    delete next.settings.method;
    delete next.settings.empReports;
    delete next.settings.typeICriteria;
    setDefinition(next);
    setError(null);
  };
  const switchModel = (model: MsaModel) => {
    if (!definition || !method) return;
    const next = withMsaMethod({ ...definition, settings: { ...definition.settings, model } }, method);
    if (next.settings.estimator === "ems" && !msaEmsApplicable(next)) next.settings.estimator = "reml";
    setDefinition(next);
  };
  const roleSelect = (key: keyof MsaDefinition["roles"], numeric: boolean) => <Select key={key} label={t(`msa.roles.${key}`)} value={definition?.roles[key]?.name ?? ""}
    onChange={(e) => {
      const field = fields.find((f) => f.name === e.target.value);
      const selected = field ? { ...field, type: numeric ? field.type : field.type === "ordinal" ? "ordinal" as const : "nominal" as const } : null;
      setDefinition((d) => {
        if (!d) return d;
        const next = { ...d, roles: { ...d.roles, [key]: selected } };
        if (key === "third" && method && method !== "typeI") {
          return withMsaMethod(next, method);
        }
        return next;
      });
    }}>
    <option value="">{t("msa.selectColumn")}</option>
    {fields.filter((f) => !numeric || f.type === "continuous").map((f) => <option key={f.name}>{f.name}</option>)}
  </Select>;
  const number = (key: keyof MsaDefinition["settings"], optional = false) => <NumberField key={key}
    label={t(definition?.study === "typeI" && key === "tolerance" ? "msa.typeI.tolerance" : `msa.settings.${key}`)}
    value={typeof definition?.settings[key] === "number" ? definition.settings[key] as number : ""}
    step="any" onValueChange={(v) => setDefinition((d) => d && { ...d, settings: { ...d.settings, [key]: v ?? (optional ? null : 0) } })} />;
  const updateEmpReports = (patch: Partial<MsaEmpReportSettings>) => setDefinition((d) => d && ({
    ...d, settings: {
      ...d.settings, empReports: {
        ...MSA_EMP_REPORT_DEFAULTS,
        ...d.settings.empReports, ...patch,
      },
    },
  }));
  const missingRoles = definition && ((gauge || definition.study === "attribute") && !definition.roles.part
    || (gauge && method !== "emp" || definition.study === "attribute") && !definition.roles.operator
    || gauge && threeOnly && !definition.roles.third
    || method === "emp" && !definition.roles.operator && (definition.roles.third || !["main", "crossed"].includes(definition.settings.model)));
  return <div className="sp-dialog-overlay">
    <div ref={ref} className="sp-dialog sp-dialog-wide sp-msa-dialog" role="dialog" aria-modal="true" aria-labelledby={titleId}
      onKeyDown={(e) => {
        if (e.key === "Escape" && !busy) { e.stopPropagation(); onCancel(); }
        if (e.key === "Tab") {
          const focusable = ref.current?.querySelectorAll<HTMLElement>("input:not(:disabled),select:not(:disabled),button:not(:disabled)");
          if (!focusable?.length) return;
          const first = focusable[0], last = focusable[focusable.length - 1];
          if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
          else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
        }
      }}>
      <div className="sp-dialog-title" id={titleId}>{t(variability ? "msa.variabilityGaugeTitle" : "msa.title")}</div>
      <div className="sp-dialog-body">
        <Field label={t("msa.name")}><TextField value={name} disabled={!!initialValue || busy} onChange={(e) => setName(e.target.value)} /></Field>
        {definition && <fieldset disabled={busy} className="sp-msa-fields">
          {variability ? <Select label={t("msa.studyLabel")} value={other ? "attribute" : "grr"}
            onChange={(e) => e.target.value === "attribute" ? switchStudy("attribute") : switchMethod("grr")}>
            <option value="grr">{t("msa.variableGauge")}</option>
            <option value="attribute">{t("msa.categories.attribute")}</option>
          </Select> : other ? <Select label={t("msa.studyLabel")} value={msaCategory(definition.study)} onChange={(e) => switchStudy(e.target.value as MsaCategory)}>
            {OTHER_STUDIES.map((study) => <option value={study} key={study}>{t(`msa.categories.${study}`)}</option>)}
          </Select> : <Select label={t("msa.methodLabel")} value={method!} onChange={(e) => switchMethod(e.target.value as MsaMethod)}>
            {MSA_METHODS.map((value) => <option value={value} key={value}>{t(`msa.methods.${value}`)}</option>)}
          </Select>}
          {gauge && <>
            <Select label={t("msa.dispersion.type")} value={definition.settings.chartDispersionType ?? "range"}
              onChange={(e) => setDefinition(withMsaDispersion(method ? withMsaMethod(definition, method) : definition, e.target.value as "range" | "standardDeviation"))}>
              {!other && <option value="range">{t("msa.dispersion.range")}</option>}
              <option value="standardDeviation">{t("msa.dispersion.standardDeviation")}</option>
            </Select>
            <Select label={t("msa.jmpModelLabel")} value={definition.settings.model}
              disabled={other} onChange={(e) => switchModel(e.target.value as MsaModel)}>
              {MSA_MODELS.filter((model) => !other || model === "nested").map((model) =>
                <option value={model} key={model}>{t(`msa.jmpModels.${model}`)}</option>)}
            </Select>
            <p className="sp-msa-note">{t(method === "emp" ? "msa.empDispersion" : "msa.dispersion.hint")}</p>
            {legacy && <p className="sp-msa-note" role="status">{t("msa.legacyJmpWorkflow")}</p>}
            {method === "emp" && <p className="sp-msa-note">{t("msa.empEstimation")}</p>}
          </>}
          <div className="sp-msa-grid">
            {roleSelect("response", definition.study !== "attribute")}
            {(gauge || definition.study === "attribute") && <>{roleSelect("part", false)}{roleSelect("operator", false)}</>}
            {gauge && !other && roleSelect("third", false)}
            {(method === "emp" || ["linearityBias", "attribute"].includes(definition.study))
              && roleSelect("reference", method === "emp" || definition.study === "linearityBias")}
            {definition.study === "stability" && roleSelect("order", true)}
            {definition.study === "typeI" && <>{number("referenceValue", true)}{number("tolerancePortion")}
              {number("tolerance", true)}
              {(["conditionalMinimum", "passMinimum"] as const).map((key) => <NumberField key={key}
                label={t(`msa.typeI.${key}`)} step="any"
                value={(definition.settings.typeICriteria ?? MSA_TYPE_I_CRITERIA)[key]}
                onValueChange={(value) => setDefinition((d) => d && ({...d, settings:{...d.settings,
                  typeICriteria:{...MSA_TYPE_I_CRITERIA,...d.settings.typeICriteria,[key]:value ?? 0},
                }}))} />)}
              <p className="sp-msa-note">{t("msa.typeI.criteriaHint")}</p>
            </>}
          </div>
          <details>
            <summary>{t("msa.analysisSettings")}</summary>
            <div className="sp-msa-grid">
              {gauge && method !== "emp" && <Select label={t("msa.estimator")} value={definition.settings.estimator}
                onChange={(e) => setDefinition({
                  ...(method ? withMsaMethod(definition, method) : definition),
                  settings: { ...definition.settings, ...(method ? { method, calculationMode: "jmpMethodV1" as const } : {}), estimator: e.target.value as "reml" | "ems" | "averageRange" },
                })}>
                <option value="reml">{t("msa.reml")}</option>
                {msaEmsApplicable(definition) && <option value="ems">{t("msa.anovaEms")}</option>}
                {method === "grr" && definition.settings.model === "crossed" && !definition.roles.third && <option value="averageRange">{t("msa.averageRange")}</option>}
              </Select>}
              {number("confidenceLevel")}{number("sigmaMultiplier")}{definition.study !== "typeI" && number("tolerance", true)}
              {(gauge || definition.study === "linearityBias") && number("historicalSigma", true)}
              {gauge && ["reml", "auto"].includes(definition.settings.estimator) && <>{number("maxIterations")}{number("convergenceLimit")}</>}
              <Select label={t("msa.settings.missingPolicy")} value={definition.settings.missingPolicy} onChange={(e) => setDefinition({ ...definition, settings: { ...definition.settings, missingPolicy: e.target.value as "exclude" | "error" } })}>
                <option value="exclude">{t("msa.exclude")}</option><option value="error">{t("msa.reject")}</option>
              </Select>
            </div>
          </details>
          {method === "emp" && <details>
            <summary>{t("msa.empReports.settingsTitle")}</summary>
            <div className="sp-msa-grid">
              <NumberField label={t("msa.empComparisons.alpha")}
                value={definition.settings.empReports?.alpha ?? 0.05} step="any"
                onValueChange={(value) => updateEmpReports({ alpha: value ?? 0 })} />
              <NumberField label={t("msa.empReports.measurementIncrement")}
                value={definition.settings.empReports?.measurementIncrement ?? ""} step="any" min={Number.MIN_VALUE}
                onValueChange={(value) => updateEmpReports({ measurementIncrement: value })} />
              {(["lowerTolerance", "upperTolerance"] as const).map((key) => <NumberField key={key}
                label={t(`msa.misclassification.${key}`)} value={definition.settings.empReports?.[key] ?? ""} step="any"
                onValueChange={(value) => updateEmpReports({ [key]: value })} />)}
              {definition.settings.empReports?.lowerTolerance != null && definition.settings.empReports.upperTolerance != null
                && <p className="sp-msa-note">{t("msa.misclassification.derivedWidth", {
                  value: definition.settings.empReports.upperTolerance - definition.settings.empReports.lowerTolerance,
                })}</p>}
              <Checkbox checked={definition.settings.empReports?.includeInteractionsInReproducibility ?? false}
                onChange={(e) => updateEmpReports({ includeInteractionsInReproducibility: e.target.checked })}>
                {t("msa.empReports.includeInteractions")}
              </Checkbox>
            </div>
          </details>}
          {!variability && <Button onClick={() => other ? switchMethod("emp") : switchStudy("attribute")}>{t(other ? "msa.primaryMethods" : "msa.otherStudies")}</Button>}
          <p className="sp-msa-note">{t("msa.explicitSettings")}</p>
          {gauge && <p className="sp-msa-note">{t("msa.factorOrder")}</p>}
        </fieldset>}
      </div>
      {error && <p role="alert">{error}</p>}
      <div className="sp-dialog-footer">
        <Button disabled={busy} onClick={onCancel}>{t("common.cancel")}</Button>
        <Button variant="primary" disabled={busy || !definition || !name.trim() || !!missingRoles} onClick={async () => {
          if (!definition) return;
          setBusy(true); setError(null);
          try {
            if (!hasDistinctMsaRoles(definition.roles)) throw new Error(t("msa.invalidRoles"));
            const toleranceError = msaToleranceError(definition.settings);
            if (toleranceError) throw new Error(t(`msa.misclassification.reasons.${toleranceError}`));
            const criteria = definition.settings.typeICriteria ?? MSA_TYPE_I_CRITERIA;
            if (definition.study === "typeI" && (!Number.isFinite(criteria.conditionalMinimum)
              || !Number.isFinite(criteria.passMinimum) || criteria.conditionalMinimum <= 0
              || criteria.passMinimum < criteria.conditionalMinimum)) throw new Error(t("msa.typeI.invalidCriteria"));
            await onSubmit(name, { sourceDatasetId: dataset.id, definition, launcher });
          }
          catch (e) { setError(formatCommandError(e)); setBusy(false); }
        }}>{busy ? t("msa.running") : t("msa.create")}</Button>
      </div>
    </div>
  </div>;
}
