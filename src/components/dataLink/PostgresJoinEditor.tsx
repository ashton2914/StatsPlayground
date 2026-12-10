import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { dataLinkService } from "@/services/dataLinkService";
import type {
  ConnectionCredentials, ConnectionDefinition, PostgresFilter, PostgresJoin,
  SourceColumn, SourceObjectRef,
} from "@/types/dataLink";

interface JoinEditorProps {
  baseColumns: SourceColumn[];
  objects: SourceObjectRef[];
  joins: PostgresJoin[];
  definition: ConnectionDefinition;
  credentials: ConnectionCredentials;
  disabled?: boolean;
  onChange: (joins: PostgresJoin[]) => void;
}

const objectKey = ({ catalog, schema, name }: SourceObjectRef) => JSON.stringify([catalog, schema, name]);

function newJoin(source: SourceObjectRef): PostgresJoin {
  return { source, kind: "inner", keys: [{ base: "", joined: "" }], columns: [], filters: [] };
}

export function PostgresJoinEditor({ baseColumns, objects, joins, definition, credentials, disabled, onChange }: JoinEditorProps) {
  const { t } = useTranslation();
  if (objects.length === 0) return null;
  return (
    <fieldset className="postgres-join-editor" disabled={disabled}>
      <legend>{t("postgresJoins.title")}</legend>
      {joins.map((join, index) => (
        <JoinRow key={index} join={join} baseColumns={baseColumns} objects={objects}
          definition={definition} credentials={credentials}
          onChange={(next) => onChange(joins.map((current, i) => i === index ? next : current))}
          onRemove={() => onChange(joins.filter((_, i) => i !== index))} />
      ))}
      <button type="button" className="btn-text" onClick={() => onChange([...joins, newJoin(objects[0])])}>
        {t("postgresJoins.add")}
      </button>
    </fieldset>
  );
}

interface JoinRowProps extends Omit<JoinEditorProps, "joins" | "disabled" | "onChange"> {
  join: PostgresJoin;
  onChange: (join: PostgresJoin) => void;
  onRemove: () => void;
}

function JoinRow({ join, baseColumns, objects, definition, credentials, onChange, onRemove }: JoinRowProps) {
  const { t } = useTranslation();
  const [columns, setColumns] = useState<SourceColumn[]>([]);
  const [schemaState, setSchemaState] = useState<"loading" | "error" | "ready">("loading");
  const source = join.source;
  useEffect(() => {
    let active = true;
    setColumns([]);
    setSchemaState("loading");
    dataLinkService.getServerSchema(definition, credentials, source).then(
      (result) => { if (active) { setColumns(result); setSchemaState("ready"); } },
      () => { if (active) setSchemaState("error"); },
    );
    return () => { active = false; };
  }, [definition, credentials, source]);

  const columnOptions = (choices: SourceColumn[], selected: string) => (
    <>
      <option value="">{t("postgresJoins.chooseColumn")}</option>
      {selected && !choices.some(({ name }) => name === selected) && <option value={selected}>{selected}</option>}
      {choices.map(({ name }) => <option key={name} value={name}>{name}</option>)}
    </>
  );
  const sourceKey = objectKey(source);
  return (
    <fieldset className="postgres-selection">
      <legend>{t("postgresJoins.source")}</legend>
      <div className="postgres-connection-grid">
        <select aria-label={t("postgresJoins.source")} value={sourceKey}
          onChange={(event) => {
            const next = objects.find((object) => objectKey(object) === event.target.value);
            if (next) onChange({ ...newJoin(next), kind: join.kind });
          }}>
          {!objects.some((object) => objectKey(object) === sourceKey) &&
            <option value={sourceKey}>{source.schema}.{source.name}</option>}
          {objects.map((object) => <option key={objectKey(object)} value={objectKey(object)}>{object.schema}.{object.name}</option>)}
        </select>
        <select aria-label={t("postgresJoins.kind")} value={join.kind}
          onChange={(event) => onChange({ ...join, kind: event.target.value === "left" ? "left" : "inner" })}>
          <option value="inner">INNER JOIN</option>
          <option value="left">LEFT JOIN</option>
        </select>
        <button type="button" onClick={onRemove}>{t("postgresJoins.remove")}</button>
      </div>
      {schemaState !== "ready" && (
        <div role="status">{t(schemaState === "error" ? "postgresJoins.schemaError" : "postgresJoins.loading")}</div>
      )}
      {join.keys.map((key, index) => {
        const changeKey = (next: typeof key) => onChange({
          ...join, keys: join.keys.map((current, i) => i === index ? next : current),
        });
        return (
          <div className="postgres-connection-grid" key={index}>
            <select aria-label={t("postgresJoins.baseKey")} value={key.base}
              onChange={(event) => changeKey({ ...key, base: event.target.value })}>
              {columnOptions(baseColumns, key.base)}
            </select>
            <select aria-label={t("postgresJoins.joinedKey")} value={key.joined}
              onChange={(event) => changeKey({ ...key, joined: event.target.value })}>
              {columnOptions(columns, key.joined)}
            </select>
            <button type="button" disabled={join.keys.length === 1}
              onClick={() => onChange({ ...join, keys: join.keys.filter((_, i) => i !== index) })}>
              {t("common.remove")}
            </button>
          </div>
        );
      })}
      <button type="button" className="btn-text" onClick={() => onChange({
        ...join, keys: [...join.keys, { base: "", joined: "" }],
      })}>{t("postgresJoins.addKey")}</button>
      <div className="postgres-selection-columns">
        {columns.map(({ name }) => {
          const selected = join.columns.find((column) => column.column === name);
          return (
            <div className="postgres-join-output" key={name}>
              <label>
                <input type="checkbox" checked={Boolean(selected)} onChange={(event) => onChange({
                  ...join,
                  columns: event.target.checked
                    ? [...join.columns, { column: name, output: `${source.name}_${name}` }]
                    : join.columns.filter(({ column }) => column !== name),
                })} />
                {name}
              </label>
              {selected && <input aria-label={t("postgresJoins.output", { name })} value={selected.output}
                onChange={(event) => onChange({
                  ...join, columns: join.columns.map((field) => field === selected
                    ? { ...field, output: event.target.value } : field),
                })} />}
            </div>
          );
        })}
      </div>
      {join.filters.map((filter, index) => {
        const changeFilter = (next: PostgresFilter) => onChange({
          ...join, filters: join.filters.map((current, i) => i === index ? next : current),
        });
        return (
          <div className="postgres-connection-grid" key={index}>
            <select aria-label={t("postgresDataLink.filterColumn")} value={filter.column}
              onChange={(event) => changeFilter({ ...filter, column: event.target.value })}>
              {columnOptions(columns, filter.column)}
            </select>
            <select aria-label={t("postgresDataLink.filterOperator")} value={filter.operator}
              onChange={(event) => changeFilter({ ...filter, operator: event.target.value as PostgresFilter["operator"] })}>
              <option value="equals">=</option><option value="atLeast">≥</option><option value="atMost">≤</option>
            </select>
            <input aria-label={t("postgresDataLink.filterValue")} value={filter.value}
              onChange={(event) => changeFilter({ ...filter, value: event.target.value })} />
            <button type="button" onClick={() => onChange({ ...join, filters: join.filters.filter((_, i) => i !== index) })}>
              {t("common.remove")}
            </button>
          </div>
        );
      })}
      <button type="button" className="btn-text" disabled={!columns.length}
        onClick={() => onChange({ ...join, filters: [...join.filters, { column: columns[0].name, operator: "equals", value: "" }] })}>
        {t("postgresDataLink.addFilter")}
      </button>
      {join.kind === "left" && <small>{t("postgresJoins.leftFilterHint")}</small>}
    </fieldset>
  );
}
