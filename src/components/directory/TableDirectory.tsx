import {useEffect,useState} from 'react';
import type {DragEvent,MouseEvent,ReactNode} from 'react';
import type {ProjectDocumentKind} from '../../types/projectPersistence';
import type {DirectoryGroup,DirectoryTable,TableDirectoryModel} from './tableDirectoryModel';
import {groupDragPayload} from './tableDirectoryModel';
import './tableDirectory.css';
interface DataLinkSource { id: string; name: string }

export interface TableDirectoryProps {
  model:TableDirectoryModel;folder:string;tableInfo?:Record<string,string>;selectedIds:(string|null)[];readOnly:boolean;
  labels:{expand:string;collapse:string;more:string;transform:string;normalize:string};
  onOpenDataLink?: (tableId: string, refresh: boolean) => void;
  dataLinkLabels?: { import: string; open: string };
  dataLinkSources?: DataLinkSource[];
  renderDataLinkSource?: (source: DataLinkSource) => ReactNode;
  onActivate:(kind:ProjectDocumentKind,id:string)=>void;
  onContextMenu:(kind:ProjectDocumentKind,id:string,event:MouseEvent)=>void;
  onRename:(id:string,name:string)=>Promise<void>;
  renameRequest?:{id:string;name:string}|null;
  onRenameEnd?:()=>void;
  onDragStart:(event:DragEvent,payload:NonNullable<ReturnType<typeof groupDragPayload>>)=>void;
}
const icons:Partial<Record<ProjectDocumentKind,string>>={table:'table',graph:'chart-pie',graphNew:'chart-line',analysis:'magnifying-glass-chart',tabulate:'table-cells-large'};
export function TableDirectory(props:TableDirectoryProps){
  const {model,folder,selectedIds,readOnly,labels}=props;const [expanded,setExpanded]=useState<Set<string>>(new Set());const [limits,setLimits]=useState<Record<string,number>>({});const [groupLimit,setGroupLimit]=useState(100);const [rename,setRename]=useState<{id:string;name:string}|null>(null);const [renaming,setRenaming]=useState(false);const [error,setError]=useState<string|null>(null);
  useEffect(()=>{setExpanded(current=>{const next=new Set(current);for(const id of selectedIds){const table=id&&model.owner.get(id);if(table&&table!==id)next.add(table);}return next;});},[model,selectedIds.join('|')]);
  const sources = props.dataLinkSources ?? [];
  const sourceIds = new Set(sources.map(({ id }) => id));
  const sourceFor = (table: DirectoryTable) => {
    const id = table.dataLink?.sourceDraftId;
    return id && sourceIds.has(id) ? id : undefined;
  };
  const embeddedSource = (group: DirectoryGroup) =>
    !group.folder && group.tables.length === 1 && group.transforms.length === 0
      ? sourceFor(group.tables[0]) : undefined;
  const folderGroups = model.groups.filter((group) => group.folder === folder);
  const groups = folderGroups.filter((group) => !embeddedSource(group));
  const branches = new Map<string, { table: DirectoryTable; group: DirectoryGroup }[]>();
  if (!folder) {
    for (const group of model.groups) {
      for (const table of group.tables) {
        const source = sourceFor(table);
        if (!source) continue;
        const entries = branches.get(source) ?? [];
        entries.push({ table, group });
        branches.set(source, entries);
      }
    }
  }
  useEffect(()=>{const request=props.renameRequest;if(request&&!readOnly&&model.groups.some(g=>g.folder===folder&&g.tables.some(t=>t.id===request.id||t.children.some(c=>c.id===request.id))))setRename(request);},[props.renameRequest?.id,props.renameRequest?.name,folder,readOnly]);
  const endRename=()=>{setRename(null);props.onRenameEnd?.();};
  const saveName=async()=>{if(!rename||renaming)return;setRenaming(true);try{await props.onRename(rename.id,rename.name);endRename();setError(null);}catch(e){setError(String(e));}finally{setRenaming(false);}};
  const importAction = (tableId: string, name: string, inline = false) => (
    <button type="button" className={inline ? "sp-datalink-import" : undefined}
      disabled={readOnly} title={props.dataLinkLabels?.import}
      aria-label={`${props.dataLinkLabels?.import}: ${name}`}
      onClick={(event) => { event.stopPropagation(); props.onOpenDataLink?.(tableId, true); }}>
      <i className="fa-solid fa-file-import" aria-hidden="true" />
    </button>
  );
  const row=(item:{id:string;name:string;kind:ProjectDocumentKind},table:boolean,hasChildren=false,linked=false)=> <div key={item.id} data-testid={`directory-document-${item.id}`} className={`dataset-item sp-table-directory-row ${selectedIds.includes(item.id)?'active':''}`} role="treeitem" aria-expanded={table&&hasChildren?expanded.has(item.id):undefined} draggable={!readOnly&&!rename&&model.diagnostics.length===0}
    onDragStart={event=>{const payload=groupDragPayload(model,item.id);if(payload)props.onDragStart(event,payload);}}
    onDragOver={event=>{event.stopPropagation();event.dataTransfer.dropEffect='none';}} onDrop={event=>{event.preventDefault();event.stopPropagation();}}
    tabIndex={linked ? 0 : undefined}
    onKeyDown={linked ? (event) => {
      if (event.target !== event.currentTarget || (event.key !== "Enter" && event.key !== " ")) return;
      event.preventDefault();
      props.onActivate(item.kind, item.id);
    } : undefined}
    onClick={()=>props.onActivate(item.kind,item.id)} onDoubleClick={()=>{if(!readOnly)setRename({id:item.id,name:item.name});}}
    onContextMenu={event=>props.onContextMenu(item.kind,item.id,event)}>
    {table?<button type="button" className="sp-directory-toggle" disabled={!hasChildren} aria-label={expanded.has(item.id)?labels.collapse:labels.expand} onClick={event=>{event.stopPropagation();setExpanded(current=>{const next=new Set(current);if(next.has(item.id))next.delete(item.id);else next.add(item.id);return next;});}}>{hasChildren?(expanded.has(item.id)?'▾':'▸'):''}</button>:null}
    <i className={`ds-icon fa-solid fa-${icons[item.kind]??'file'}`} aria-hidden="true"/>
    {rename?.id===item.id?<input className="ds-rename-input" autoFocus value={rename.name} disabled={renaming} onClick={e=>e.stopPropagation()} onChange={e=>setRename({...rename,name:e.target.value})} onBlur={()=>void saveName()} onKeyDown={e=>{if(e.key==='Enter')void saveName();if(e.key==='Escape')endRename();}}/>:<span className="ds-name">{item.name}</span>}
    {table&&props.tableInfo?.[item.id]&&<span className="ds-info">{props.tableInfo[item.id]}</span>}
    {linked && props.onOpenDataLink && importAction(item.id, item.name, true)}
  </div>;
  const renderGroup=(group:DirectoryGroup)=><div key={group.id} className={`sp-table-group ${group.transforms.length?'sp-table-group-linked':''}`} data-testid={`directory-group-${group.id}`}>
    {group.transforms.length>0&&<div className="sp-table-group-controls" draggable={!readOnly&&model.diagnostics.length===0} onDragStart={e=>props.onDragStart(e,groupDragPayload(model,group.tables[0].id)!)}>
      {group.transforms.length===1?<button type="button" title={group.transforms[0].name} aria-label={`${labels.transform}: ${group.transforms[0].name}`} onClick={()=>props.onActivate('transform',group.transforms[0].id)}><i className="fa-solid fa-shuffle"/></button>:<details><summary aria-label={labels.transform}><i className="fa-solid fa-shuffle"/></summary><div className="sp-table-transform-list">{group.transforms.map(t=><button key={t.id} onClick={()=>props.onActivate('transform',t.id)}>{t.name}</button>)}</div></details>}
    </div>}
    <div className="sp-table-group-tables">{group.needsNormalization&&<span className="sp-directory-warning">{labels.normalize}</span>}{group.tables.slice(0,limits[group.id]??200).map(table=><div key={table.id} className="sp-directory-table">{table.dataLink && props.onOpenDataLink && !sourceFor(table) ? (
      <div className="sp-datalink-group">
        <div className="sp-table-group-controls">
          {importAction(table.id, table.dataLink.name)}
        </div>
        <div className="sp-datalink-rows">
          <button type="button" className="dataset-item sp-table-directory-row sp-datalink-source" title={props.dataLinkLabels?.open}
            onClick={() => props.onOpenDataLink?.(table.id, false)}>
            <span className="sp-directory-toggle" aria-hidden="true" />
            <i className="ds-icon fa-solid fa-database" aria-hidden="true" /><span className="ds-name">{table.dataLink.name}</span>
          </button>
          {row({...table,kind:'table'},true,table.children.length>0)}
        </div>
      </div>
    ) : row({...table,kind:'table'},true,table.children.length>0,Boolean(sourceFor(table)))}{expanded.has(table.id)&&<div className="sp-table-owned" role="group">{table.children.slice(0,limits[table.id]??100).map(child=>row(child,false))}{table.children.length>(limits[table.id]??100)&&<button onClick={()=>setLimits({...limits,[table.id]:(limits[table.id]??100)+100})}>{labels.more}</button>}</div>}</div>)}{group.tables.length>(limits[group.id]??200)&&<button onClick={()=>setLimits({...limits,[group.id]:(limits[group.id]??200)+200})}>{labels.more}</button>}</div>
  </div>;
  const renderSource = (source: DataLinkSource) => {
    const { id, name } = source;
    const entries = branches.get(id) ?? [];
    const limitKey = `datalink:${id}`;
    const limit = limits[limitKey] ?? 100;
    return (
      <div key={id} className="sp-datalink-tree" data-testid={`directory-datalink-${id}`}>
        {props.renderDataLinkSource?.(source)}
        {entries.length > 0 && <div className="sp-datalink-branches" role="group" aria-label={name}>
          {entries.slice(0, limit).map(({ table, group }) => (
            <div key={table.id} className="sp-datalink-branch">
              {embeddedSource(group) ? renderGroup(group) : (
                <div className="sp-datalink-reference">
                  <button type="button" className={`dataset-item sp-table-directory-row sp-datalink-reference-button${selectedIds.includes(table.id) ? " active" : ""}`}
                    title={table.folder ? `${table.folder}/${table.name}` : table.name}
                    data-testid={`directory-datalink-table-${table.id}`}
                    onClick={() => props.onActivate("table", table.id)}
                    onContextMenu={(event) => props.onContextMenu("table", table.id, event)}>
                    <i className="ds-icon fa-solid fa-table" aria-hidden="true" />
                    <span className="ds-name">{table.name}</span>
                    {props.tableInfo?.[table.id] && <span className="ds-info">{props.tableInfo[table.id]}</span>}
                  </button>
                  {props.onOpenDataLink && importAction(table.id, table.name, true)}
                </div>
              )}
            </div>
          ))}
          {entries.length > limit && <button type="button" onClick={() => setLimits({ ...limits, [limitKey]: limit + 100 })}>{labels.more}</button>}
        </div>}
      </div>
    );
  };

  return <div className="sp-table-directory" role="tree">{error && <div role="alert">{error}</div>}
    {!folder && sources.map(renderSource)}
    {groups.slice(0, groupLimit).map(renderGroup)}
    {groups.length > groupLimit && <button type="button" onClick={() => setGroupLimit(groupLimit + 100)}>{labels.more}</button>}
  </div>;
}
