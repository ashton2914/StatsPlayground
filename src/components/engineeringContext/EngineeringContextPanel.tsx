import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { AnalysisButton } from "@/components/analysis/presentation/AnalysisButton";
import { AnalysisFrame } from "@/components/analysis/presentation/AnalysisFrame";
import { AnalysisTable } from "@/components/analysis/presentation/AnalysisTable";
import { createEngineeringContextStore } from "@/stores/useEngineeringContextStore";
import { useProjectStore } from "@/stores/useProjectStore";
import type { DatasetMeta } from "@/types/data";
import type { EngineeringContextField } from "@/types/engineeringContext";
import { EngineeringContextEditor } from "./EngineeringContextEditor";
import "./engineeringContext.css";

const PRIMARY_FIELDS: EngineeringContextField[] = [
  "partNumber", "subPartNumber", "devicePartNumber", "description", "revisionNumber", "developmentStage", "dimId", "projectCodeName",
];
const PAGE_SIZE = 5;

export function EngineeringContextPanel({ datasets, sourceDatasetId, scope }: {
  datasets: DatasetMeta[]; sourceDatasetId: string | null; scope: object | null;
}) {
  const { t } = useTranslation();
  const [useContext] = useState(() => createEngineeringContextStore());
  const state = useContext();
  const readOnly = useProjectStore(project => project.readOnly);
  const [selection, setSelection] = useState<{
    scope: object | null; source: string | null; id: string;
  } | null>(null);
  const selectedId = selection?.scope === scope && selection.source === sourceDatasetId
    ? selection.id : sourceDatasetId;
  const dataset = datasets.find((item) => item.id === selectedId);
  const [page, setPage] = useState<{ scope: object; id: string; generation: number; offset: number } | null>(null);
  const offset = page?.scope === scope && page.id === dataset?.id && page.generation === dataset?.generation
    ? page.offset : 0;
  const request = useMemo(() => dataset && scope ? {
    datasetId: dataset.id, generation: dataset.generation, offset, limit: PAGE_SIZE,
  } : null, [dataset?.id, dataset?.generation, offset, scope]);
  const { load, clear } = state;
  useEffect(() => {
    if (request && scope) void load(scope, request);
    else clear();
    return clear;
  }, [scope, request, load, clear]);
  const current = state.scope === scope && state.request === request;
  const data = current ? state.data : null;
  const missing = data ? PRIMARY_FIELDS.filter((field) => !data.columns.some((column) => column.field === field)) : [];
  const label = (field: EngineeringContextField) => t(`engineeringContext.fields.${field}`);

  return (
    <AnalysisFrame title={t("engineeringContext.title")} defaultExpanded={false}
      className="engineering-context" contentPadding="compact">
      <label className="engineering-context-source">
        <span>{t("engineeringContext.source")}</span>
        <select value={dataset?.id ?? ""} onChange={(event) => {
          setSelection({ scope, source: sourceDatasetId, id: event.currentTarget.value });
          setPage(null);
        }}>
          <option value="">{t("engineeringContext.chooseSource")}</option>
          {datasets.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}
        </select>
      </label>
      <p className="engineering-context-note">{t("engineeringContext.fileOnly")}</p>
      {request && (!current || state.status === "loading") && <p role="status">{t("common.loading")}</p>}
      {current && state.error && <div role="alert">
        <p>{t("engineeringContext.failed")}: {state.error}</p>
        <AnalysisButton onClick={() => { if (scope && request) void load(scope, request); }}>
          {t("engineeringContext.retry")}
        </AnalysisButton>
      </div>}
      {current && state.saveError && <p role="alert">{t("engineeringContext.saveFailed")}: {state.saveError}</p>}
      {data && <>
        <p className="engineering-context-note">{t("engineeringContext.totals", {
          contexts: data.totalContexts, rows: data.totalRows,
        })}</p>
        {data.columns.length === 0 && <>
          <p>{t("engineeringContext.noFields")}</p>
          <EngineeringContextEditor key={`${data.datasetId}:${data.generation}:unclassified`}
            data={data} contextId="unclassified" disabled={readOnly} busy={state.saving}
            onSave={values => scope && request ? state.save(scope, {
              source: request, contextId: "unclassified", values, expectedRevision: data.manualValues.unclassified?.revision ?? null,
            }) : Promise.resolve(false)} />
        </>}
        {missing.length > 0 && <p className="engineering-context-note">
          {t("engineeringContext.notProvided")}: {missing.map(label).join(", ")}
        </p>}
        {data.contexts.map((group) => (
          <div className="engineering-context-group" key={`${data.datasetId}:${data.generation}:${group.contextId}`}>
            <p>{t("engineeringContext.provenance", { rows: group.rowCount, rowId: group.sourceRowId })}</p>
            <EngineeringContextEditor data={data} contextId={group.contextId} disabled={readOnly} busy={state.saving}
              onSave={values => scope && request ? state.save(scope, {
                source: request, contextId: group.contextId, values, expectedRevision: data.manualValues[group.contextId]?.revision ?? null,
              }) : Promise.resolve(false)} />
            <AnalysisTable title={t("engineeringContext.title")} framed={false} width="wide"
              columns={[
                { key: "field", label: t("engineeringContext.field"), rowHeader: true },
                { key: "value", label: t("engineeringContext.value") },
                { key: "column", label: t("engineeringContext.column") },
              ]}
              rows={data.columns.map((column) => {
                const value = group.values.find((entry) => entry.columnId === column.columnId);
                return { key: column.columnId, cells: [
                  label(column.field),
                  value?.value == null ? t("engineeringContext.notProvided")
                    : <>{value.value}{value.truncated && <span> ({t("engineeringContext.truncated")})</span>}</>,
                  column.columnName,
                ] };
              })} />
          </div>
        ))}
        {data.totalContexts > PAGE_SIZE && <div className="engineering-context-pages">
          <AnalysisButton disabled={offset === 0} onClick={() => {
            if (scope && dataset) setPage({ scope, id: dataset.id, generation: dataset.generation, offset: Math.max(0, offset - PAGE_SIZE) });
          }}>{t("engineeringContext.previous")}</AnalysisButton>
          <AnalysisButton disabled={offset + PAGE_SIZE >= data.totalContexts} onClick={() => {
            if (scope && dataset) setPage({ scope, id: dataset.id, generation: dataset.generation, offset: offset + PAGE_SIZE });
          }}>{t("engineeringContext.next")}</AnalysisButton>
        </div>}
        {data.columns.length > 0 && <p className="engineering-context-note">{t("engineeringContext.relationshipCaution")}</p>}
      </>}
    </AnalysisFrame>
  );
}
