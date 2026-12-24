import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { ProcessScreeningEditorItem } from "@/components/analysis/adapters/processScreeningAnalysisAdapter";
import { Button, Checkbox, Field, Select, TextField } from "@/components/ui";
import { inferFieldType, type FieldRef } from "@/graphCore/types";
import { dataService } from "@/services/dataService";
import type { DatasetMeta } from "@/types/data";
import { createProcessScreeningDefinition, isProcessScreeningDefinition, type ProcessScreeningDefinition } from "@/types/processScreening";
import "./processScreening.css";

export function ProcessScreeningDialog({ dataset, defaultName, initialValue, onCancel, onSubmit }: {
  dataset: DatasetMeta;
  defaultName: string;
  initialValue?: ProcessScreeningEditorItem;
  onCancel: () => void;
  onSubmit: (name: string, item: ProcessScreeningEditorItem) => Promise<void>;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  const form = useRef<HTMLFormElement>(null);
  const submitting = useRef(false);
  const [fields, setFields] = useState<FieldRef[]>([]);
  const [definition, setDefinition] = useState<ProcessScreeningDefinition>(() =>
    initialValue ? structuredClone(initialValue.definition) : createProcessScreeningDefinition([]));
  const [name, setName] = useState(defaultName);
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    void Promise.all([dataService.getColumns(dataset.id), dataService.getColumnDisplayProps(dataset.id)])
      .then(([columns, props]) => {
        if (!active) return;
        const numeric = columns.flatMap(([name, sqlType], index): FieldRef[] => {
          const role = props.find((p) => p.colIndex === index)?.extras?.role;
          const type = role === "nominal" || role === "ordinal" || role === "continuous" ? role : inferFieldType(sqlType);
          return type === "continuous" && inferFieldType(sqlType) === "continuous" ? [{ name, type }] : [];
        });
        setFields(numeric);
        if (!initialValue) setDefinition(createProcessScreeningDefinition(numeric.slice(0, 2)));
        setLoading(false);
      }).catch((e: unknown) => { if (active) { setError(String(e)); setLoading(false); } });
    return () => { active = false; };
  }, [dataset.id]);
  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    form.current?.querySelector<HTMLElement>("input:not(:disabled),select:not(:disabled),button:not(:disabled)")?.focus();
    return () => previous?.focus();
  }, []);
  const rolesAvailable = isProcessScreeningDefinition(definition)
    && [...definition.responses, ...(definition.order ? [definition.order] : [])]
      .every((selected) => fields.some((f) => f.name === selected.name));
  return <div className="sp-dialog-overlay">
    <form ref={form} className="sp-dialog sp-screening-dialog" role="dialog" aria-modal="true" aria-labelledby={titleId}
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
        if (!rolesAvailable || !name.trim() || submitting.current || loading) return;
        submitting.current = true;
        setBusy(true); setError(null);
        try { await onSubmit(name.trim(), { sourceDatasetId: dataset.id, definition }); }
        catch (e: unknown) { setError(String(e)); }
        finally { submitting.current = false; setBusy(false); }
      }}>
      <div className="sp-dialog-title" id={titleId}>{t("processScreening.title")}</div>
      <div className="sp-dialog-body">
        <Field label={t("msa.name")}><TextField value={name} onChange={(e) => setName(e.target.value)}
          disabled={!!initialValue || busy} required /></Field>
        {loading && <p role="status">{t("common.loading")}</p>}
        <fieldset className="sp-screening-fields">
          <legend>{t("processScreening.responses")}</legend>
          {fields.map((f) => <Checkbox key={f.name}
            checked={definition.responses.some((selected) => selected.name === f.name)}
            disabled={busy || loading || f.name === definition.order?.name
              || (definition.responses.length >= 64 && !definition.responses.some((selected) => selected.name === f.name))}
            onChange={(e) => setDefinition({ ...definition, responses: e.target.checked
              ? [...definition.responses, f] : definition.responses.filter((selected) => selected.name !== f.name) })}>{f.name}</Checkbox>)}
        </fieldset>
        <Select label={t("controlChart.order")} value={definition.order?.name ?? ""} disabled={busy || loading}
          onChange={(e) => setDefinition({ ...definition,
            order: fields.find((f) => f.name === e.target.value) ?? null })}>
          <option value="">{t("processScreening.rowOrder")}</option>
          {definition.order && !fields.some((f) => f.name === definition.order?.name)
            && <option value={definition.order.name}>{definition.order.name}</option>}
          {fields.filter((f) => !definition.responses.some((selected) => selected.name === f.name))
            .map((f) => <option key={f.name} value={f.name}>{f.name}</option>)}
        </Select>
        <p>{t("processScreening.inputHint")}</p>
        <p>{t("processScreening.missingHint")}</p>
        {!loading && !rolesAvailable && <p role="alert">{t(fields.length ? "processScreening.invalidDefinition" : "processScreening.noColumns")}</p>}
        {error && <p role="alert">{error}</p>}
      </div>
      <div className="sp-dialog-footer">
        <Button type="button" onClick={onCancel} disabled={busy}>{t("common.cancel")}</Button>
        <Button type="submit" variant="primary" disabled={busy || loading || !rolesAvailable || !name.trim()}>
          {t(busy ? "processScreening.running" : initialValue ? "common.apply" : "msa.create")}
        </Button>
      </div>
    </form>
  </div>;
}
