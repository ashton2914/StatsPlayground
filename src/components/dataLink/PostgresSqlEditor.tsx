import { useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { dataLinkService } from "@/services/dataLinkService";
import type {
  ConnectionCredentials, ConnectionDefinition, PostgresQueryDefinition,
  PostgresQueryDescription, PostgresQueryParameter, PostgresSelection, SourceObjectRef,
} from "@/types/dataLink";

interface Props {
  definition: ConnectionDefinition;
  credentials: ConnectionCredentials;
  object: SourceObjectRef;
  selection: PostgresSelection;
  queryDraft?: PostgresQueryDefinition;
  disabled: boolean;
  readOnly?: boolean;
  onChange: (selection: PostgresSelection) => void;
}

export function PostgresSqlEditor({ definition, credentials, object, selection, queryDraft, disabled, readOnly, onChange }: Props) {
  const { t } = useTranslation();
  const descriptionId = useId();
  const [showGenerated, setShowGenerated] = useState(false);
  const [cachedQuery, setCachedQuery] = useState<PostgresQueryDefinition>(queryDraft ?? selection.customQuery ?? { version: 1, sql: "", parameters: [] });
  const [description, setDescription] = useState<{ key: string; value: PostgresQueryDescription } | null>(null);
  const [status, setStatus] = useState<"valid" | "busy" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const revision = useRef(0);
  const selectionKey = JSON.stringify(selection);
  const generated = description?.key === selectionKey ? description.value : null;
  const expanded = showGenerated && generated !== null;
  const customQuery = selection.customQuery;
  const change = (query: PostgresQueryDefinition | undefined) => {
    revision.current++;
    setStatus(null);
    setError(null);
    if (query) {
      setCachedQuery(query);
    }
    onChange({ ...selection, customQuery: query });
  };
  const reportError = (failure: unknown) => setError(
    typeof failure === "string" ? failure
      : failure && typeof failure === "object" && "message" in failure ? String(failure.message)
      : t("postgresSql.validationFailed"),
  );
  const validate = async () => {
    if (!customQuery) return;
    const requestRevision = revision.current;
    setStatus("busy");
    setError(null);
    try {
      await dataLinkService.validatePostgresQuery(customQuery);
      if (requestRevision === revision.current) setStatus("valid");
    } catch (failure) {
      if (requestRevision === revision.current) { setStatus(null); reportError(failure); }
    }
  };
  const describe = async () => {
    setStatus("busy");
    setError(null);
    try {
      const value = await dataLinkService.describePostgresQuery(definition, credentials, { ...object, selection });
      setDescription({ key: selectionKey, value });
      setShowGenerated(true);
    } catch (failure) {
      reportError(failure);
    } finally {
      setStatus(null);
    }
  };
  const editParameter = (index: number, patch: Partial<PostgresQueryParameter>) => {
    if (customQuery) change({ ...customQuery, parameters: customQuery.parameters.map((parameter, i) => i === index ? { ...parameter, ...patch } : parameter) });
  };
  return (
    <fieldset className="postgres-sql-editor" disabled={disabled || status === "busy"}>
      <legend>{t("postgresSql.title")}</legend>
      <button
        type="button"
        className="btn-text"
        aria-expanded={expanded}
        aria-controls={descriptionId}
        onClick={() => {
          if (expanded) setShowGenerated(false);
          else void describe();
        }}
      >
        {t(expanded ? "postgresSql.hideGenerated" : "postgresSql.showGenerated")}
      </button>
      <div id={descriptionId} className="postgres-sql-description" hidden={!expanded}>
        {generated && (
          <>
            <pre aria-label={t("postgresSql.generated")}>{generated.sql}</pre>
            <strong>{t("postgresSql.parameters")}</strong>
            <pre>{JSON.stringify(generated.parameters, null, 2)}</pre>
            <strong>{t("postgresSql.previewWrapper")}</strong>
            <pre>{generated.previewSql}</pre>
            <p>{t("postgresSql.previewLimit", { limit: generated.previewLimit, fetch: generated.previewFetchLimit, parameter: generated.parameters.length + 1 })}</p>
          </>
        )}
      </div>
      <label>
        <input type="checkbox" checked={Boolean(customQuery)} disabled={readOnly}
          onChange={(event) => change(event.target.checked ? (cachedQuery.sql ? cachedQuery : {
            version: 1, sql: generated?.sql ?? "", parameters: generated?.parameters ?? [],
          }) : undefined)} />
        {t("postgresSql.useCustom")}
      </label>
      {customQuery && (
        <>
          <label>
            <span>{t("postgresSql.sql")}</span>
            <textarea value={customQuery.sql} rows={7} maxLength={262144} spellCheck={false} readOnly={readOnly}
              onChange={(event) => change({ ...customQuery, sql: event.target.value })} />
          </label>
          <p>{t("postgresSql.editNote")}</p>
          {customQuery.parameters.map((parameter, index) => (
            <div className="postgres-sql-parameter" key={index}>
              <span>${index + 1}</span>
              <select aria-label={t("postgresSql.parameterType", { index: index + 1 })} value={parameter.type} disabled={readOnly}
                onChange={(event) => editParameter(index, { type: event.target.value as PostgresQueryParameter["type"] })}>
                <option value="text">text</option><option value="int8">int8</option>
                <option value="float8">float8</option><option value="bool">bool</option>
              </select>
              <input aria-label={t("postgresSql.parameterValue", { index: index + 1 })} value={parameter.value ?? ""} disabled={parameter.value === null} readOnly={readOnly}
                onChange={(event) => editParameter(index, { value: event.target.value })} />
              <label><input type="checkbox" checked={parameter.value === null} disabled={readOnly}
                onChange={(event) => editParameter(index, { value: event.target.checked ? null : "" })} />NULL</label>
              <button type="button" className="btn-text" aria-label={t("postgresSql.removeParameter", { index: index + 1 })} disabled={readOnly}
                onClick={() => change({ ...customQuery, parameters: customQuery.parameters.filter((_, i) => i !== index) })}>{t("common.remove")}</button>
            </div>
          ))}
          <button type="button" className="btn-text" disabled={readOnly} onClick={() => change({ ...customQuery, parameters: [...customQuery.parameters, { type: "text", value: "" }] })}>{t("postgresSql.addParameter")}</button>
          <button type="button" className="btn-text" onClick={() => void validate()}>{t("postgresSql.validate")}</button>
          {status === "valid" && <p role="status">{t("postgresSql.valid")}</p>}
        </>
      )}
      {error && <p className="datalink-error" role="alert">{error}</p>}
    </fieldset>
  );
}
