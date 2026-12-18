import { useEffect, useMemo, useState } from "react";
import { createDiscriminantDocument } from "@/components/analysis/adapters/discriminantAnalysisAdapter";
import { AnalysisView } from "@/components/analysis/AnalysisView";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import { DiscriminantDialog } from "@/components/multivariate/DiscriminantDialog";
import i18n from "@/i18n";
import { dataService } from "@/services/dataService";
import type { DatasetMeta } from "@/types/data";
import { createDiscriminantDefinition } from "@/types/discriminant";
import "@/index.css";
import "@/App.css";

const dataset:DatasetMeta={id:"data",name:"Classes",sourceType:"manual",sourcePath:null,rowCount:5,colCount:2,generation:4,createdAt:"now",updatedAt:"now"};
const item=createDiscriminantDocument("da","DA",{sourceDatasetId:"data",definition:createDiscriminantDefinition([
  {name:"X",columnId:"x",type:"continuous"},{name:"G",columnId:"g",type:"nominal"}])});
export function DiscriminantHarness({dialog=false}:{dialog?:boolean}){
  const [ready,setReady]=useState(false),[saved,setSaved]=useState("");
  const runtime=useMemo<UseAnalysisExecutionRuntime>(()=>({
    getDatasetGeneration:async()=>4,
    runDiscriminant:async({definition:_,...identity})=>({...identity,result:{
      groups:["A","B"],counts:[2,2],means:[[0],[1]],priors:[0.5,0.5],excluded:0,eigenvalues:[1],
      constants:[0,0],linear:[[0],[1]],precision:[[[1]],[[1]]],training:{matrix:[[2,0],[0,2]],accuracy:1,byClass:[1,1]},
      validation:null,validationError:"Too few rows",
      rows:[0,0,1,1,null].map((truth,i)=>({id:truth===null?"unknown":String(i),truth,predicted:truth??0,posterior:truth?[0,1]:[1,0],
        validated:null,validationPosterior:null,values:[truth??0],scores:[truth??0],tie:false}))}})
  }),[]);
  useEffect(()=>{
    const old=dataService.getColumnDescriptors,props=dataService.getColumnDisplayProps;
    dataService.getColumnDescriptors=async()=>[{name:"X",columnId:"x",sqlType:"DOUBLE"},{name:"G",columnId:"g",sqlType:"VARCHAR"}];
    dataService.getColumnDisplayProps=async()=>[];
    void i18n.changeLanguage("en").then(()=>setReady(true));
    return ()=>{dataService.getColumnDescriptors=old;dataService.getColumnDisplayProps=props;};
  },[]);
  if(!ready)return null;
  return dialog?<div><DiscriminantDialog dataset={dataset} defaultName="DA" onCancel={()=>{}}
    onSubmit={async(_,value)=>setSaved(JSON.stringify(value.definition))}/><output>{saved}</output></div>
    :<AnalysisView item={item} dataset={dataset} runtime={runtime}/>;
}
