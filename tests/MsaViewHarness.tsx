import { useEffect, useState } from "react";

import { AnalysisView } from "../src/components/analysis/AnalysisView";
import { MsaDialog } from "../src/components/msa/MsaDialog";
import { dataService } from "../src/services/dataService";
import { createMsaDocument } from "../src/components/analysis/adapters/msaAnalysisAdapter";
import { createMsaDefinition, type MsaResponse } from "../src/types/msa";
import type { DatasetMeta } from "../src/types/data";
import i18n from "../src/i18n";
import "../src/index.css";
import "../src/components/msa/msa.css";

export function MsaViewHarness({ locale="en", dark=false, dispersionType }: {locale?:string;dark?:boolean;dispersionType?:"range"|"standardDeviation"}) {
  useEffect(()=>{document.documentElement.dataset.theme=dark?"dark":"light";void i18n.changeLanguage(locale);},[dark,locale]);
  const definition=createMsaDefinition({name:"Measurement",type:"continuous"});
  definition.study="typeI";definition.settings.referenceValue=10;definition.settings.tolerance=30;
  if(dispersionType) {
    definition.study="crossed";definition.settings.chartDispersionType=dispersionType;
    definition.settings.estimator=dispersionType==="range"?"averageRange":"reml";
    definition.roles.part={name:"Part",type:"nominal"};definition.roles.operator={name:"Operator",type:"nominal"};
  }
  const item=createMsaDocument("msa-1","Reference gauge",{sourceDatasetId:"fixture",definition});
  const dataset:DatasetMeta={id:"fixture",name:"Shareable reference",sourcePath:null,sourceType:"manual",rowCount:3,colCount:1,generation:0,createdAt:"now",updatedAt:"now"};
  return <div style={{width:"100%",minWidth:0}} lang={locale}><AnalysisView item={item} dataset={dataset}
    runtime={{getDatasetGeneration:async()=>0,runMsa:async(request):Promise<MsaResponse>=>{
      const {definition,...identity}=request;
      return {...identity,study:definition.study,calculationMode:definition.settings.calculationMode,
        ...(dispersionType?{model:definition.settings.model}:{}),
        estimator:dispersionType ? definition.settings.estimator==="averageRange"?"averageRange":"boundedREML":"sampleStandardDeviation",observations:3,iterations:0,convergenceScore:null,
        metrics:[{code:"mean",value:11,unavailableReason:null},{code:"bias",value:1,unavailableReason:null},{code:"cg",value:1,unavailableReason:null},{code:"cgk",value:2/3,unavailableReason:null}],
        components:[],agreements:[],warnings:[],exclusions:[{rowId:"4",reason:"missing"}],
        dispersion:dispersionType ? {chartType:dispersionType,average:dispersionType==="range"?4:2,subgroups:[
          {operator:"A",part:"P1",third:null,count:3,value:dispersionType==="range"?4:2,unavailableReason:null},
          {operator:"A",part:"P2",third:null,count:1,value:null,unavailableReason:"singletonSubgroup"},
        ]}:null,
        points:[10,11,12].map((y,i)=>({rowId:String(i+1),x:i+1,y,group:"measurements",fitted:10,lower:7,upper:13})),
      };
    }}} /></div>;
}

export function MsaGaugeDialogHarness({legacy=true, locale="en", dark=false}: {legacy?:boolean;locale?:string;dark?:boolean}) {
  const [submitted,setSubmitted]=useState("");
  const [submittedDefinition,setSubmittedDefinition]=useState("");
  useEffect(() => { document.documentElement.dataset.theme=dark?"dark":"light";void i18n.changeLanguage(locale); }, [locale,dark]);
  dataService.getColumns=async()=>[["Measurement","DOUBLE"],["Part","VARCHAR"],["Operator","VARCHAR"],["Third","VARCHAR"]];
  dataService.getColumnDisplayProps=async()=>[];
  const definition=createMsaDefinition({name:"Measurement",type:"continuous"});
  definition.roles.part={name:"Part",type:"nominal"};definition.roles.operator={name:"Operator",type:"nominal"};
  if(legacy) {
    delete definition.settings.chartDispersionType;
    delete definition.settings.calculationMode;
  }
  const dataset:DatasetMeta={id:"gauge",name:"Gauge fixture",sourcePath:null,sourceType:"manual",rowCount:12,colCount:3,generation:0,createdAt:"now",updatedAt:"now"};
  return <><MsaDialog dataset={dataset} defaultName="Gauge" initialValue={{sourceDatasetId:"gauge",definition}}
    onCancel={()=>{}} onSubmit={async(_name,item)=>{setSubmitted(JSON.stringify(item.definition.settings));setSubmittedDefinition(JSON.stringify(item.definition));}}/>
    <output aria-label="Submitted MSA" style={{overflowWrap:"anywhere"}}>{submitted}</output>
    <output aria-label="Submitted definition" style={{overflowWrap:"anywhere"}}>{submittedDefinition}</output></>;
}

export function MsaAttributeDialogHarness() {
  useEffect(() => { void i18n.changeLanguage("en"); }, []);
  dataService.getColumns = async () => [["Rating", "VARCHAR"], ["Item", "VARCHAR"], ["Rater", "VARCHAR"]];
  dataService.getColumnDisplayProps = async () => [];
  const dataset: DatasetMeta = {
    id: "attribute", name: "Attribute fixture", sourcePath: null, sourceType: "manual",
    rowCount: 24, colCount: 3, generation: 0, createdAt: "now", updatedAt: "now",
  };
  return <MsaDialog dataset={dataset} defaultName="Attribute gauge" onCancel={() => {}} onSubmit={async () => {}} />;
}
