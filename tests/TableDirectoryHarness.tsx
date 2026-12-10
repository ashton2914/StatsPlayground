import {useState} from 'react';
import {TableDirectory} from '../src/components/directory/TableDirectory';
import {buildTableDirectory} from '../src/components/directory/tableDirectoryModel';
import type {ProjectTopology} from '../src/types/projectPersistence';
const initial:ProjectTopology={epoch:1,committedRevision:10,diagnostics:[],dataLinks:[{tableId:"X",name:"Cell A source"}],tables:['A','B','X'].map(id=>({id,name:id==='A'?'Experiment.sptb':id,folder:'',revision:1})),transforms:[{id:'ab',name:'Subset',revision:1,operationKind:'subset',inputs:[{role:'source',tableId:'A'}],outputTableId:'B'}],ownedDocuments:[['g','graph'],['gn','graphNew'],['dist','analysis'],['fit','analysis'],['model','analysis'],['hyp','analysis'],['tab','tabulate']].map(([id,kind])=>({id,name:id,kind:kind as 'graph',tableId:id==='tab'?'B':'A',revision:1})).concat([{id:'linked-graph',name:'Linked graph',kind:'graph',tableId:'X',revision:1}])};
export function TableDirectoryHarness({readOnly=false,fail=false,withDataLinkSources=false,busy=false,refreshed=false}:{readOnly?:boolean;fail?:boolean;withDataLinkSources?:boolean;busy?:boolean;refreshed?:boolean}){
 const [topology,setTopology]=useState(initial);const [selected,setSelected]=useState<string[]>([]);const [error,setError]=useState('');const [payload,setPayload]=useState('');const [folder,setFolder]=useState('Folder');const [calls,setCalls]=useState(0);const [refreshes,setRefreshes]=useState<string[]>([]);const model=buildTableDirectory(withDataLinkSources ? {
  ...topology,
  tables: [...topology.tables, {id: 'Y', name: 'Y', folder: 'Folder', revision: 1}, {id: 'Z', name: 'Z', folder: '', revision: 1}, {id: 'J', name: 'J', folder: '', revision: 1}],
  transforms: [...topology.transforms, {id:'xb',name:'Join',revision:1,operationKind:'join',inputs:[{role:'left',tableId:'X'},{role:'right',tableId:'B'}],outputTableId:'J'}],
  dataLinks: [{tableId: 'X', name: 'Cell A source', sourceDraftId: 'source-a'}, {tableId: 'Y', name: 'Folder source', sourceDraftId: 'source-a'}, {tableId: 'Z', name: 'Other source', sourceDraftId: 'source-b'}, {tableId: 'A', name: 'Transform source', sourceDraftId: 'source-b'}],
 } : {
  ...topology,
  dataLinks: topology.dataLinks?.map(link=>({...link,lastSuccessfulRefreshAt:refreshed?'2026-12-09T05:00:00Z':null})),
 },[]);
 const drop=(event:React.DragEvent,target:string)=>{event.preventDefault();const p=JSON.parse(event.dataTransfer.getData('application/x-sp-item'));setCalls(n=>n+1);if(fail){setError('move failed');return;}const group=model.groups.find(g=>g.tables.some(t=>t.id===p.tableId))!;setTopology({...topology,committedRevision:topology.committedRevision+1,tables:topology.tables.map(t=>group.tables.some(m=>m.id===t.id)?{...t,folder:target}:t)});};
 const directory=(path:string)=><TableDirectory model={model} folder={path} readOnly={readOnly} refreshBusy={busy} selectedIds={selected}
  labels={{expand:'Expand table',collapse:'Collapse table',more:'More',transform:'Transform',normalize:'Normalize'}}
  dataLinkLabels={{import:"Reimport",refresh:"Refresh",lastRefresh:"Last successful refresh",never:"Not refreshed yet"}}
  dataLinkSources={withDataLinkSources ? [{id:"source-a",name:"DataLink 1"},{id:"source-b",name:"DataLink 2"}] : undefined}
  renderDataLinkSource={({id,name})=><button onClick={()=>setSelected([id])}>{name}</button>}
  onActivateDataLink={id=>setSelected([id])}
  onRefreshDataLink={id=>setRefreshes(current=>[...current,`source:${id}`])}
  onOpenDataLink={(id,refresh)=>setSelected([id,refresh?"reimport":"open"])}
  onRefreshTransform={(id,output)=>setRefreshes(current=>[...current,`${id}:${output}`])}
  onActivate={(_,id)=>setSelected([id])} onContextMenu={()=>{}}
  onRename={async(id,name)=>setTopology({...topology,tables:topology.tables.map(t=>t.id===id?{...t,name}:t)})}
  onDragStart={(e,p)=>{const raw=JSON.stringify(p);e.dataTransfer.setData('application/x-sp-item',raw);setPayload(raw);}}/>;
 return <><input aria-label="Folder name" value={folder} onChange={e=>setFolder(e.target.value)}/><section data-testid="root" onDragOver={e=>e.preventDefault()} onDrop={e=>drop(e,'')}><h3 data-testid="root-drop-zone">Root</h3>{directory('')}</section><section data-testid="folder" onDragOver={e=>e.preventDefault()} onDrop={e=>drop(e,folder)}><h3>{folder}</h3>{directory(folder)}</section><output data-testid="refreshes">{refreshes.join(",")}</output><output data-testid="selected">{selected.join(',')}</output><output data-testid="payload">{payload}</output><output data-testid="calls">{calls}</output>{error&&<div role="alert">{error}</div>}</>;
}
