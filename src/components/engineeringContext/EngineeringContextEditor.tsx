import { useState } from "react";
import { useTranslation } from "react-i18next";

import { AnalysisButton } from "@/components/analysis/presentation/AnalysisButton";
import { Field, TextField } from "@/components/ui";
import { EDITABLE_ENGINEERING_CONTEXT_FIELDS } from "@/types/engineeringContext";
import type { EngineeringContext, EngineeringContextEdits } from "@/types/engineeringContext";

export function EngineeringContextEditor({ data, contextId, disabled, busy, onSave }: {
  data: EngineeringContext; contextId: string; disabled: boolean; busy: boolean;
  onSave: (values: EngineeringContextEdits) => Promise<boolean>;
}) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState<EngineeringContextEdits | null>(null);
  const manual = data.manualValues[contextId]?.values ?? {};
  const group = data.contexts.find(item => item.contextId === contextId);
  const fileValue = (field: typeof EDITABLE_ENGINEERING_CONTEXT_FIELDS[number]) => {
    const ids = data.columns.filter(column => column.field === field).map(column => column.columnId);
    const values = [...new Set(group?.values.filter(value => ids.includes(value.columnId) && value.value !== null).map(value => value.value) ?? [])];
    return values.length === 1 ? values[0] ?? "" : "";
  };
  const initial = () => Object.fromEntries(EDITABLE_ENGINEERING_CONTEXT_FIELDS.map(field => [field, manual[field] ?? fileValue(field)])) as EngineeringContextEdits;
  const save = async (values: EngineeringContextEdits) => {
    if (await onSave(values)) setDraft(null);
  };
  return <div className="engineering-context-editor">
    {Object.keys(manual).length > 0 && <dl className="engineering-context-manual" aria-label={t("engineeringContext.manual")}>
      {EDITABLE_ENGINEERING_CONTEXT_FIELDS.filter(field => manual[field] !== undefined).map(field => <div key={field}>
        <dt>{t(`engineeringContext.fields.${field}`)} ({t("engineeringContext.manual")})</dt>
        <dd>{manual[field] || t("engineeringContext.emptyValue")}</dd>
      </div>)}
    </dl>}
    {draft === null ? <div className="engineering-context-actions">
      <AnalysisButton disabled={disabled || busy} onClick={() => setDraft(initial())}>{t("engineeringContext.edit")}</AnalysisButton>
      {Object.keys(manual).length > 0 && <AnalysisButton disabled={disabled || busy} onClick={() => { void save({}); }}>
        {t("engineeringContext.reset")}
      </AnalysisButton>}
    </div> : <form onSubmit={event => {
      event.preventDefault();
      const values = { ...manual };
      const original = initial();
      for (const field of EDITABLE_ENGINEERING_CONTEXT_FIELDS) {
        if (draft[field] !== original[field]) values[field] = draft[field] ?? "";
      }
      void save(values);
    }}>
      <div className="engineering-context-fields">
        {EDITABLE_ENGINEERING_CONTEXT_FIELDS.map(field => <Field key={field} label={t(`engineeringContext.fields.${field}`)}>
          <TextField value={draft[field] ?? ""} disabled={disabled || busy}
            onChange={event => setDraft({ ...draft, [field]: event.currentTarget.value })} />
        </Field>)}
      </div>
      <p className="engineering-context-note">{t("engineeringContext.editHint")}</p>
      <div className="engineering-context-actions">
        <AnalysisButton type="submit" disabled={disabled || busy}>{t("engineeringContext.save")}</AnalysisButton>
        <AnalysisButton disabled={busy} onClick={() => setDraft(null)}>{t("common.cancel")}</AnalysisButton>
      </div>
    </form>}
  </div>;
}
