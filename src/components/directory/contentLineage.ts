import type { ProjectDocumentKind, ProjectTransformLink } from "@/types/projectPersistence";

import type { DirectoryTable, TableDirectoryModel } from "./tableDirectoryModel";

export interface ContentSource {
  id: string;
  name: string;
}

export interface ContentNode {
  id: string;
  name: string;
  kind: ProjectDocumentKind | "dataLinkSource";
  table?: DirectoryTable;
  transform?: ProjectTransformLink;
  source?: ContentSource;
  additionalInputs?: Pick<DirectoryTable, "id" | "name">[];
  children: ContentNode[];
  needsNormalization?: boolean;
  producerId?: string;
}

export function buildContentLineage(model: TableDirectoryModel, sources: ContentSource[]) {
  const parents = new Map<string, string>();
  const sourceNodes = new Map<string, ContentNode>(sources.map((source) => [
    source.id, { ...source, kind: "dataLinkSource", children: [] } satisfies ContentNode,
  ]));
  const folders = new Map<string, ContentNode[]>([["", [...sourceNodes.values()]]]);

  const attach = (parent: ContentNode, child: ContentNode) => {
    parent.children.push(child);
    parents.set(child.id, parent.id);
  };

  for (const group of model.groups) {
    const roots = folders.get(group.folder) ?? [];
    folders.set(group.folder, roots);
    const tables = new Map(group.tables.map((table): [string, ContentNode] => [
      table.id, { id: table.id, name: table.name, kind: "table", table, children: [] },
    ]));

    for (const table of group.tables) {
      const node = tables.get(table.id)!;
      for (const document of table.children) {
        attach(node, { id: document.id, name: document.name, kind: document.kind, children: [] });
      }
    }

    for (const transform of group.transforms) {
      const output = tables.get(transform.outputTableId);
      const [primaryInput, ...otherInputs] = [...new Set(transform.inputs.map(({ tableId }) => tableId))];
      const input = tables.get(primaryInput);
      const node: ContentNode = {
        id: transform.id, name: transform.name, kind: "transform", transform, children: [],
        additionalInputs: otherInputs.flatMap((id) => {
          const linked = tables.get(id);
          return linked ? [{ id, name: linked.name }] : [];
        }),
      };

      // Broken or cyclic relationships leave the documents reachable at the folder level.
      if (model.diagnostics.length || !input || !output) {
        roots.push(node);
        continue;
      }
      attach(input, node);
      output.producerId = transform.id;
      attach(node, output);
    }

    if (group.needsNormalization && tables.size) tables.values().next().value!.needsNormalization = true;
    for (const node of tables.values()) {
      const id = node.table?.dataLink?.sourceDraftId;
      const source = id ? sourceNodes.get(id) : undefined;
      if (source) node.source = source;
      if (parents.has(node.id)) continue;
      if (!group.folder && source) attach(source, node);
      else roots.push(node);
    }
  }
  return { folders, parents };
}
