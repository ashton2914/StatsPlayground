import { useEffect, useMemo, useState } from "react";
import type { DragEvent, MouseEvent, ReactNode } from "react";
import { useTranslation } from "react-i18next";

import type { ProjectDocumentKind } from "@/types/projectPersistence";

import { buildContentLineage, type ContentNode, type ContentSource } from "./contentLineage";
import { groupDragPayload, type TableDirectoryModel } from "./tableDirectoryModel";
import "./tableDirectory.css";

export interface TableDirectoryProps {
  model: TableDirectoryModel;
  folder: string;
  tableInfo?: Record<string, string>;
  selectedIds: (string | null)[];
  readOnly: boolean;
  labels: { expand: string; collapse: string; more: string; transform: string; normalize: string };
  onRefreshTransform?: (transformId: string, outputTableId: string) => void;
  refreshingTransformId?: string | null;
  onOpenDataLink?: (tableId: string, refresh: boolean) => void;
  onRefreshDataLink?: (tableId: string) => void;
  refreshBusy?: boolean;
  dataLinkLabels?: { import: string; refresh?: string; lastRefresh?: string; never?: string };
  dataLinkSources?: ContentSource[];
  renderDataLinkSource?: (source: ContentSource) => ReactNode;
  onActivateDataLink?: (id: string) => void;
  collapseVersion?: number;
  onActivate: (kind: ProjectDocumentKind, id: string) => void;
  onContextMenu: (kind: ProjectDocumentKind, id: string, event: MouseEvent) => void;
  onRename: (id: string, name: string) => Promise<void>;
  renameRequest?: { id: string; name: string } | null;
  onRenameEnd?: () => void;
  onDragStart: (event: DragEvent, payload: NonNullable<ReturnType<typeof groupDragPayload>>) => void;
}

const icons: Partial<Record<ContentNode["kind"], string>> = {
  table: "table", graph: "chart-pie", graphNew: "chart-line", analysis: "magnifying-glass-chart",
  tabulate: "table-cells-large", transform: "shuffle",
};

export function TableDirectory(props: TableDirectoryProps) {
  const { model, folder, selectedIds, readOnly, labels, onRenameEnd } = props;
  const { t } = useTranslation();
  const layout = useMemo(() => buildContentLineage(model, props.dataLinkSources ?? []), [model, props.dataLinkSources]);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [collapseAll, setCollapseAll] = useState(Boolean(props.collapseVersion));
  const [limits, setLimits] = useState<Record<string, number>>({});
  const [rename, setRename] = useState<{ id: string; name: string } | null>(null);
  const [renaming, setRenaming] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const selectionKey = selectedIds.filter(Boolean).join("|");
  useEffect(() => {
    const open: Record<string, boolean> = {};
    for (const id of selectionKey.split("|")) {
      let parent = layout.parents.get(id);
      while (parent) {
        open[parent] = true;
        parent = layout.parents.get(parent);
      }
    }
    if (Object.keys(open).length) setExpanded((current) => ({ ...current, ...open }));
  }, [layout, selectionKey]);

  useEffect(() => {
    if (!props.collapseVersion) return;
    setCollapseAll(true);
    setExpanded({});
  }, [props.collapseVersion]);

  const renameId = props.renameRequest?.id;
  const renameName = props.renameRequest?.name;
  useEffect(() => {
    if (renameId && renameName !== undefined && !readOnly &&
      model.groups.some((group) => group.folder === folder && group.tables.some((table) =>
        table.id === renameId || table.children.some((document) => document.id === renameId)))) {
      setRename({ id: renameId, name: renameName });
    }
  }, [folder, model, readOnly, renameId, renameName]);

  const endRename = () => {
    setRename(null);
    onRenameEnd?.();
  };
  const saveName = async () => {
    if (!rename || renaming) return;
    setRenaming(true);
    try {
      await props.onRename(rename.id, rename.name);
      endRename();
      setError(null);
    } catch (failure) {
      setError(String(failure));
    } finally {
      setRenaming(false);
    }
  };

  const renderList = (nodes: ContentNode[], parentId: string, depth: number) => {
    const limit = limits[parentId] ?? 100;
    return <>
      {nodes.slice(0, limit).map((node) => renderNode(node, depth))}
      {nodes.length > limit && <button type="button" onClick={() => setLimits({ ...limits, [parentId]: limit + 100 })}>{labels.more}</button>}
    </>;
  };

  const renderNode = (node: ContentNode, depth: number): ReactNode => {
    const isSource = node.kind === "dataLinkSource";
    const hasChildren = node.children.length > 0;
    const isExpanded = expanded[node.id] ?? (!collapseAll && (
      isSource || Boolean(node.source || node.producerId)
      || node.children.some((child) => child.kind === "table" || child.kind === "transform")
    ));
    const operation = node.transform && t(`tableOp.${node.transform.operationKind}`, { defaultValue: labels.transform });
    const transformId = node.transform?.id ?? node.producerId;
    const refreshTarget = node.transform?.outputTableId ?? node.id;
    const refreshesTransform = Boolean(transformId && props.onRefreshTransform && !model.diagnostics.length);
    const refreshing = refreshesTransform && props.refreshingTransformId === transformId;
    const refreshText = node.transform ? t("workspace.contentRunTransform") : t("workspace.contentRefreshTable");
    const dataLink = node.table?.dataLink;
    const refreshDisabled = readOnly || props.refreshBusy || Boolean(props.refreshingTransformId);
    const isRenaming = rename?.id === node.id;
    const drag = groupDragPayload(model, node.id);
    const toggle = hasChildren ? (
      <button type="button" className="sp-directory-toggle"
        aria-label={isExpanded ? labels.collapse : labels.expand}
        onClick={(event) => { event.stopPropagation(); setExpanded((current) => ({ ...current, [node.id]: !isExpanded })); }}>
        <i className={`fa-solid fa-chevron-${isExpanded ? "down" : "right"}`} aria-hidden="true" />
      </button>
    ) : <span className="sp-directory-toggle" aria-hidden="true" />;

    return (
      <div key={node.id} className="sp-content-node"
        data-testid={isSource ? `directory-datalink-${node.id}` : undefined}>
        {isSource ? (
          <div className="sp-content-source-row" role="treeitem" aria-expanded={hasChildren ? isExpanded : undefined}>
            {toggle}
            {props.renderDataLinkSource?.({ id: node.id, name: node.name })}
          </div>
        ) : (
          <div data-testid={`directory-document-${node.id}`}
            className={`dataset-item sp-table-directory-row${selectedIds.includes(node.id) ? " active" : ""}`}
            role="treeitem" tabIndex={0} aria-expanded={hasChildren ? isExpanded : undefined}
            draggable={Boolean(drag && !readOnly && !rename && model.diagnostics.length === 0)}
            onDragStart={(event) => { if (drag) props.onDragStart(event, drag); }}
            onDragOver={(event) => { event.stopPropagation(); event.dataTransfer.dropEffect = "none"; }}
            onDrop={(event) => { event.preventDefault(); event.stopPropagation(); }}
            onClick={() => props.onActivate(node.kind as ProjectDocumentKind, node.id)}
            onKeyDown={(event) => {
              if (event.target !== event.currentTarget || (event.key !== "Enter" && event.key !== " ")) return;
              event.preventDefault();
              props.onActivate(node.kind as ProjectDocumentKind, node.id);
            }}
            onDoubleClick={() => { if (!readOnly && !node.transform) setRename({ id: node.id, name: node.name }); }}
            onContextMenu={(event) => props.onContextMenu(node.kind as ProjectDocumentKind, node.id, event)}>
            {toggle}
            <i className={`ds-icon fa-solid fa-${icons[node.kind] ?? "file"}`} aria-hidden="true" />
            {isRenaming ? (
              <input className="ds-rename-input" autoFocus value={rename.name} disabled={renaming}
                onClick={(event) => event.stopPropagation()} onChange={(event) => setRename({ ...rename, name: event.target.value })}
                onBlur={() => void saveName()} onKeyDown={(event) => {
                  if (event.key === "Enter") void saveName();
                  if (event.key === "Escape") endRename();
                }} />
            ) : <span className="ds-name" title={node.name}>{node.name}</span>}
            {operation && <span className="sp-content-kind">{operation}</span>}
            {node.table && props.tableInfo?.[node.id] && <span className="ds-info">{props.tableInfo[node.id]}</span>}
            {refreshesTransform && transformId ? (
              <button type="button" className="sp-content-action" disabled={refreshDisabled}
                title={refreshText} aria-label={`${refreshText}: ${node.name}`} aria-busy={refreshing}
                onClick={(event) => { event.stopPropagation(); props.onRefreshTransform?.(transformId, refreshTarget); }}
                onDoubleClick={(event) => event.stopPropagation()}>
                <i className={`fa-solid fa-arrows-rotate${refreshing ? " fa-spin" : ""}`} aria-hidden="true" />
              </button>
            ) : null}
            {dataLink && props.onRefreshDataLink && (
              <button type="button" className="sp-content-action" disabled={refreshDisabled}
                title={props.dataLinkLabels?.refresh} aria-label={`${props.dataLinkLabels?.refresh}: ${node.name}`}
                onClick={(event) => { event.stopPropagation(); props.onRefreshDataLink?.(node.id); }}
                onDoubleClick={(event) => event.stopPropagation()}>
                <i className="fa-solid fa-arrows-rotate" aria-hidden="true" />
              </button>
            )}
            {dataLink && props.onOpenDataLink && (
              <button type="button" className="sp-content-action" disabled={refreshDisabled}
                title={props.dataLinkLabels?.import} aria-label={`${props.dataLinkLabels?.import}: ${node.name}`}
                onClick={(event) => { event.stopPropagation(); props.onOpenDataLink?.(node.id, true); }}
                onDoubleClick={(event) => event.stopPropagation()}>
                <i className="fa-solid fa-file-import" aria-hidden="true" />
              </button>
            )}
          </div>
        )}
        {dataLink && (!node.source || layout.parents.get(node.id) !== node.source.id) && (
          <div className="sp-content-references">
            <button type="button" className="btn-text" onClick={() => node.source
              ? props.onActivateDataLink?.(node.source.id)
              : props.onOpenDataLink?.(node.id, false)}>
              {t("workspace.contentSource", { name: node.source?.name ?? dataLink.name })}
            </button>
          </div>
        )}
        {dataLink && props.dataLinkLabels?.lastRefresh && (
          <small className="sp-content-refresh-time" title={props.dataLinkLabels.lastRefresh}>
            {props.dataLinkLabels.lastRefresh}: {dataLink.lastSuccessfulRefreshAt
              ? new Date(dataLink.lastSuccessfulRefreshAt).toLocaleString()
              : props.dataLinkLabels.never}
          </small>
        )}
        {!!node.additionalInputs?.length && (
          <div className="sp-content-references">
            <span>{t("workspace.contentOtherInputs")}</span>
            {node.additionalInputs.map((input) => <button type="button" className="btn-text" key={input.id}
              onClick={() => props.onActivate("table", input.id)}>{input.name}</button>)}
          </div>
        )}
        {node.needsNormalization && <span className="sp-content-warning">{labels.normalize}</span>}
        {hasChildren && isExpanded && (
          <div className={`sp-content-children${depth >= 5 ? " sp-content-children-compact" : ""}`} role="group">
            {renderList(node.children, node.id, depth + 1)}
          </div>
        )}
      </div>
    );
  };

  return <div className="sp-table-directory" role="tree">
    {error && <div role="alert">{error}</div>}
    {renderList(layout.folders.get(folder) ?? [], `folder:${folder}`, 0)}
  </div>;
}
