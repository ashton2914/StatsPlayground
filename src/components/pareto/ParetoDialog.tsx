import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { ParetoEditorItem } from "@/components/analysis/adapters/paretoAnalysisAdapter";
import { Button, Field, Select, TextField } from "@/components/ui";
import { inferFieldType, type FieldRef } from "@/graphCore/types";
import { dataService } from "@/services/dataService";
import type { DatasetMeta } from "@/types/data";
import { createParetoDefinition, type ParetoDefinition } from "@/types/pareto";
import "./pareto.css";

export function ParetoDialog({ dataset, defaultName, initialValue, onCancel, onSubmit }: {
  dataset: DatasetMeta;
  defaultName: string;
  initialValue?: ParetoEditorItem;
  onCancel: () => void;
  onSubmit: (name: string, item: ParetoEditorItem) => Promise<void>;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  const form = useRef<HTMLFormElement>(null);
  const submitting = useRef(false);
  const [fields, setFields] = useState<FieldRef[]>([]);
  const [definition, setDefinition] = useState<ParetoDefinition | null>(() =>
    initialValue ? structuredClone(initialValue.definition) : null);
  const [name, setName] = useState(defaultName);
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    void Promise.all([dataService.getColumns(dataset.id), dataService.getColumnDisplayProps(dataset.id)])
      .then(([columns, props]) => {
        if (!active) return;
        const next = columns.map(([name, sqlType], index): FieldRef => {
          const role = props.find((p) => p.colIndex === index)?.extras?.role;
          return { name, type: role === "nominal" || role === "ordinal" || role === "continuous" ? role : inferFieldType(sqlType) };
        });
        setFields(next);
        if (!initialValue) {
          const category = next.find((f) => f.type !== "continuous") ?? next[0];
          if (category) setDefinition(createParetoDefinition(category));
          else setError(t("pareto.noColumns"));
        }
        setLoading(false);
      }).catch((e: unknown) => { if (active) { setError(String(e)); setLoading(false); } });
    return () => { active = false; };
  }, [dataset.id]);
  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    form.current?.querySelector<HTMLElement>("input:not(:disabled),select:not(:disabled),button:not(:disabled)")?.focus();
    return () => previous?.focus();
  }, []);
  const rolesAvailable = definition != null && fields.some((f) => f.name === definition.category.name)
    && (!definition.frequency || fields.some((f) => f.name === definition.frequency?.name && f.type === "continuous"));
  return <div className="sp-dialog-overlay">
    <form ref={form} className="sp-dialog sp-pareto-dialog" role="dialog" aria-modal="true" aria-labelledby={titleId}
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
        if (!definition || !rolesAvailable || submitting.current || loading) return;
        submitting.current = true;
        setBusy(true); setError(null);
        try { await onSubmit(name.trim(), { sourceDatasetId: dataset.id, definition }); }
        catch (e: unknown) { setError(String(e)); }
        finally { submitting.current = false; setBusy(false); }
      }}>
      <div className="sp-dialog-title" id={titleId}>{t("pareto.title")}</div>
      <div className="sp-dialog-body">
        <Field label={t("msa.name")}><TextField value={name} onChange={(e) => setName(e.target.value)}
          disabled={!!initialValue || busy} required /></Field>
        {loading && <p role="status">{t("common.loading")}</p>}
        {definition && <fieldset disabled={busy || loading} className="sp-pareto-fields">
          <Select label={t("pareto.category")} value={definition.category.name} required onChange={(e) => {
            const category = fields.find((f) => f.name === e.target.value);
            if (category) setDefinition({ ...definition, category: { ...category, type: "nominal" },
              frequency: definition.frequency?.name === category.name ? null : definition.frequency });
          }}>
            {!fields.some((f) => f.name === definition.category.name) && <option value={definition.category.name}>{definition.category.name}</option>}
            {fields.map((f) => <option key={f.name} value={f.name}>{f.name}</option>)}
          </Select>
          <Select label={t("pareto.frequency")} value={definition.frequency?.name ?? ""} onChange={(e) =>
            setDefinition({ ...definition, frequency: fields.find((f) => f.name === e.target.value) ?? null })}>
            <option value="">{t("pareto.countRows")}</option>
            {fields.filter((f) => f.type === "continuous" && f.name !== definition.category.name)
              .map((f) => <option key={f.name} value={f.name}>{f.name}</option>)}
          </Select>
        </fieldset>}
        <p>{t("pareto.inputHint")}</p>
        {!loading && definition && !rolesAvailable && <p role="alert">{t("pareto.missingColumns")}</p>}
        {error && <p role="alert">{error}</p>}
      </div>
      <div className="sp-dialog-footer">
        <Button type="button" onClick={onCancel} disabled={busy}>{t("common.cancel")}</Button>
        <Button type="submit" variant="primary" disabled={busy || loading || !rolesAvailable || !name.trim()}>
          {t(busy ? "pareto.running" : initialValue ? "common.apply" : "msa.create")}
        </Button>
      </div>
    </form>
  </div>;
}
