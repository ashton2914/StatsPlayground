import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { Button, Field, NumberField, Select, TextField } from "@/components/ui";
import { inferFieldType } from "@/graphCore/types";
import { dataService } from "@/services/dataService";
import type { DatasetMeta } from "@/types/data";
import type { MultivariateField } from "@/types/multivariate";
import { createMultivariateCorrelationDefinition, isMultivariateCorrelationDefinition, type MultivariateCorrelationDefinition } from "@/types/multivariateCorrelation";
import { MultivariateRoles } from "./MultivariateRoles";
import "./multivariate.css";

type Editor<D> = { sourceDatasetId: string; definition: D };
export interface NumericDialogProps<D> {
  runLabel?: string;
  worksheetSummary?: (definition: D) => ReactNode;
  initialColumnCount?: number;
  defaultCandidate?: (field: MultivariateField) => boolean;
  dataset: DatasetMeta; defaultName: string; initialValue?: Editor<D>;
  onCancel: () => void; onSubmit: (name: string, value: Editor<D>) => Promise<void>;
}

export function NumericDialog<D extends { variables: MultivariateField[] }>(props: NumericDialogProps<D> & {
  create: (fields: MultivariateField[]) => D; validate: (definition: D) => boolean;
  title: string; invalid: string; children: (definition: D, setDefinition: (d: D) => void, disabled: boolean, fields: MultivariateField[]) => ReactNode;
}) {
  const { t } = useTranslation();
  return <RoleDialog {...props} selected={d => d.variables}>
    {(d,set,disabled,fields) => <>
      <MultivariateRoles fields={fields} selected={d.variables} label={t("multivariate.variables")} disabled={disabled}
        onChange={variables => set({ ...d, variables })} />
      {props.children(d,set,disabled,fields)}
    </>}
  </RoleDialog>;
}

export function RoleDialog<D>({
  runLabel, worksheetSummary,
  dataset, defaultName, initialValue, onCancel, onSubmit, create, validate, title, invalid, children, selected, categorical = false, initialColumnCount = 2, defaultCandidate,
}: NumericDialogProps<D> & {
  create: (fields: MultivariateField[]) => D; validate: (definition: D) => boolean;
  selected: (definition: D) => MultivariateField[];
  categorical?: boolean;
  title: string; invalid: string; children: (definition: D, setDefinition: (d: D) => void, disabled: boolean, fields: MultivariateField[]) => ReactNode;
}) {
  const { t } = useTranslation();
  const titleId = useId(), form = useRef<HTMLFormElement>(null), submitting = useRef(false);
  const [definition, setDefinition] = useState(() => initialValue ? structuredClone(initialValue.definition) : create([]));
  const [fields, setFields] = useState<MultivariateField[]>([]), [name, setName] = useState(defaultName);
  const [loading, setLoading] = useState(true), [busy, setBusy] = useState(false), [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    setLoading(true);
    void Promise.all([dataService.getColumnDescriptors(dataset.id), dataService.getColumnDisplayProps(dataset.id)]).then(([columns, props]) => {
      if (!active) return;
      const available = columns.flatMap((column, i): MultivariateField[] => {
        const role = props.find((p) => p.colIndex === i)?.extras?.role;
        const type = role ?? inferFieldType(column.sqlType);
        if (categorical && (type === "nominal" || type === "ordinal"))
          return [{ columnId: column.columnId, name: column.name, type }];
        return inferFieldType(column.sqlType) === "continuous" && (role === undefined || role === "continuous")
          ? [{ columnId: column.columnId, name: column.name, type: "continuous" }] : [];
      });
      setFields(available);
      if (!initialValue) {
        const candidates = defaultCandidate ? available.filter(defaultCandidate) : available;
        setDefinition(current => selected(current).length ? current : create(categorical ? candidates : candidates.slice(0,initialColumnCount)));
      }
      setLoading(false);
    }).catch((e: unknown) => { if (active) { setError(String(e)); setLoading(false); } });
    return () => { active = false; };
  }, [dataset.id, dataset.generation, dataset.updatedAt]);
  useEffect(() => {
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    form.current?.querySelector<HTMLElement>("input:not(:disabled),button:not(:disabled)")?.focus();
    return () => previous?.focus();
  }, []);
  const valid = validate(definition) && selected(definition).every((f) =>
    fields.some((available) => available.columnId === f.columnId && available.name === f.name && available.type === f.type));
  return <div className="sp-dialog-overlay">
    <form ref={form} className="sp-dialog sp-multivariate-dialog" role="dialog" aria-modal="true" aria-labelledby={titleId}
      onKeyDown={(e) => {
        if (e.key === "Escape") { e.stopPropagation(); if (!submitting.current) onCancel(); }
        if (e.key === "Tab") {
          const nodes = form.current?.querySelectorAll<HTMLElement>("input:not(:disabled),select:not(:disabled),button:not(:disabled)");
          if (!nodes?.length) return;
          if (e.shiftKey && document.activeElement === nodes[0]) { e.preventDefault(); nodes[nodes.length - 1].focus(); }
          else if (!e.shiftKey && document.activeElement === nodes[nodes.length - 1]) { e.preventDefault(); nodes[0].focus(); }
        }
      }}
      onSubmit={async (e) => {
        e.preventDefault();
        if (submitting.current || loading || !valid || !name.trim()) return;
        submitting.current = true; setBusy(true); setError(null);
        try { await onSubmit(name.trim(), { sourceDatasetId: dataset.id, definition }); }
        catch (e: unknown) { setError(String(e)); }
        finally { submitting.current = false; setBusy(false); }
      }}>
      <div className="sp-dialog-title" id={titleId}>{title}</div>
      <div className="sp-dialog-body">
        <Field label={t("msa.name")}><TextField value={name} onChange={(e) => setName(e.target.value)} disabled={busy || !!initialValue} required /></Field>
        {!worksheetSummary && <p>{t("multivariate.worksheetScope")}</p>}
        {loading && <p role="status">{t("common.loading")}</p>}
        {children(definition, setDefinition, busy || loading, fields)}
        {!loading && !valid && <p role="alert">{invalid}</p>}
        {error && <p role="alert">{error}</p>}
      </div>
      <div className={worksheetSummary ? "sp-dialog-footer sp-multivariate-scope-footer" : "sp-dialog-footer"}>
        {worksheetSummary && <div aria-live="polite">{!loading && worksheetSummary(definition)}</div>}
        <Button type="button" disabled={busy} onClick={onCancel}>{t("common.cancel")}</Button>
        <Button type="submit" variant="primary" disabled={busy || loading || !valid || !name.trim()}>
          {busy ? t("multivariate.running") : !initialValue && runLabel ? runLabel : t("common.apply")}
        </Button>
      </div>
    </form>
  </div>;
}

function likelyId(field: MultivariateField) {
  return /^(?:id|sample|(?:row|sample)[ _-]?id)$/i.test(field.name.trim());
}

export function CorrelationDialog(props: NumericDialogProps<MultivariateCorrelationDefinition>) {
  const { t } = useTranslation();
  return <NumericDialog {...props} title={t("multivariate.correlation.title")} invalid={t("multivariate.invalidDefinition")}
    defaultCandidate={field => !likelyId(field)} create={createMultivariateCorrelationDefinition} validate={isMultivariateCorrelationDefinition}>
    {(definition, setDefinition, disabled, fields) => <>
        {fields.some(likelyId) && <p role="note">{t("multivariate.correlation.possibleIds", {
          names: fields.filter(likelyId).map(field => field.name).join(", "),
        })}</p>}
        <Select label={t("multivariate.method")} value={definition.method} disabled={disabled}
          onChange={(e) => { const method = e.target.value; if (method === "pearson" || method === "spearman" || method === "kendall") setDefinition({ ...definition, method }); }}>
          {(["pearson", "spearman", "kendall"] as const).map((method) => <option value={method} key={method}>{t(`multivariate.correlation.methods.${method}`)}</option>)}
        </Select>
        <Select label={t("multivariate.missing")} value={definition.missingPolicy} disabled={disabled}
          onChange={(e) => { const missingPolicy = e.target.value; if (missingPolicy === "pairwise" || missingPolicy === "listwise") setDefinition({ ...definition, missingPolicy }); }}>
          {(["pairwise", "listwise"] as const).map((policy) => <option key={policy} value={policy}>{t(`multivariate.correlation.${policy}`)}</option>)}
        </Select>
        <Select label={t("multivariate.correlation.adjustment")} value={definition.pAdjustment} disabled={disabled}
          onChange={(e) => { const pAdjustment = e.target.value; if (pAdjustment === "none" || pAdjustment === "holm") setDefinition({ ...definition, pAdjustment }); }}>
          <option value="none">{t("multivariate.correlation.unadjusted")}</option><option value="holm">{t("multivariate.correlation.holm")}</option>
        </Select>
        <NumberField label={t("multivariate.confidence")} value={definition.confidenceLevel ? Number((definition.confidenceLevel * 100).toFixed(8)) : ""} min={50} max={99.9} step={0.1} disabled={disabled}
          onValueChange={(value) => setDefinition({ ...definition, confidenceLevel: value === null ? 0 : value / 100 })} />
    </>}
  </NumericDialog>;
}
