import { useEffect } from "react";

import { AnalysisView } from "../src/components/analysis/AnalysisView";
import { MsaDialog } from "../src/components/msa/MsaDialog";
import { dataService } from "../src/services/dataService";
import { createMsaDocument } from "../src/components/analysis/adapters/msaAnalysisAdapter";
import { createMsaDefinition, type MsaResponse } from "../src/types/msa";
import type { DatasetMeta } from "../src/types/data";
import i18n from "../src/i18n";
import "../src/index.css";
import "../src/components/msa/msa.css";

export function MsaViewHarness({ locale="en", dark=false }: {locale?:string;dark?:boolean}) {
  useEffect(()=>{document.documentElement.dataset.theme=dark?"dark":"light";void i18n.changeLanguage(locale);},[dark,locale]);
  const definition=createMsaDefinition({name:"Measurement",type:"continuous"});
  definition.study="typeI";definition.settings.referenceValue=10;definition.settings.tolerance=30;
  const item=createMsaDocument("msa-1","Reference gauge",{sourceDatasetId:"fixture",definition});
  const dataset:DatasetMeta={id:"fixture",name:"Shareable reference",sourcePath:null,sourceType:"manual",rowCount:3,colCount:1,generation:0,createdAt:"now",updatedAt:"now"};
  return <div style={{width:"100%",minWidth:0}} lang={locale}><AnalysisView item={item} dataset={dataset}
    runtime={{getDatasetGeneration:async()=>0,runMsa:async(request):Promise<MsaResponse>=>{
      const {definition,...identity}=request;
      return {...identity,study:definition.study,estimator:"sampleStandardDeviation",observations:3,iterations:0,convergenceScore:null,
        metrics:[{code:"mean",value:11,unavailableReason:null},{code:"bias",value:1,unavailableReason:null},{code:"cg",value:1,unavailableReason:null},{code:"cgk",value:2/3,unavailableReason:null}],
        components:[],agreements:[],warnings:[],exclusions:[{rowId:"4",reason:"missing"}],
        points:[10,11,12].map((y,i)=>({rowId:String(i+1),x:i+1,y,group:"measurements",fitted:10,lower:7,upper:13})),
      };
    }}} /></div>;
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
