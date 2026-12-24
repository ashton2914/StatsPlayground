import { useEffect, useMemo, useRef, useState } from "react";

import { AnalysisView } from "../src/components/analysis/AnalysisView";
import { CommandExecutionError } from "../src/applicationCommands/runtime";
import { MsaDialog } from "../src/components/msa/MsaDialog";
import { dataService } from "../src/services/dataService";
import { createMsaDocument } from "../src/components/analysis/adapters/msaAnalysisAdapter";
import { createMsaDefinition, withMsaMethod, type MsaLauncher, type MsaMethod, type MsaRequest, type MsaResponse, type MsaStudy, type MsaChartPreferences, type MsaTypeICriteria } from "../src/types/msa";
import type { DatasetMeta } from "../src/types/data";
import type { MsaEmpGrrReport, MsaEmpReports, MsaEmpReportSettings } from "../src/types/msaEmp";
import { shiftSettings, shiftResponse } from "./msaEmpShiftFixture";
import type { MsaEmpShiftRequest } from "../src/types/msaEmpShift";
import i18n from "../src/i18n";
import "../src/index.css";
import "../src/components/msa/msa.css";

function empReportFixture(): MsaEmpReports {
  const grr = (convention: "emp" | "aiag"): MsaEmpGrrReport => ({
    convention,
    includesInteractions: convention === "aiag",
    modelVariance: 13,
    excludedInteractionVariance: convention === "emp" ? 2 : 0,
    components: [
      ["repeatability", 1], ["reproducibility", convention === "emp" ? 1 : 3],
      ["interaction", 2], ["gaugeRR", convention === "emp" ? 2 : 4],
      ["partVariation", 9], ["totalVariation", 13],
    ].map(([source, variance]) => ({
      source: String(source), variance: Number(variance), standardDeviation: Math.sqrt(Number(variance)),
      studyVariation: 6 * Math.sqrt(Number(variance)), contributionPercent: 100 * Number(variance) / 13,
      studyPercent: 100 * Math.sqrt(Number(variance) / 13), tolerancePercent: null, boundary: false,
    })),
    statistics: [{ code: "distinctCategories", value: 2, unavailableReason: null }],
    discriminationRatios: [{ source: "part", value: 2.345207879911715, unavailableReason: null }],
  });
  return {
    schemaVersion: 1, empGaugeRr: grr("emp"), aiagGaugeRr: grr("aiag"),
    effectiveResolution: {
      currentIncrement: 0.1, incrementSource: "explicit", lowerBoundIncrement: 0.067449,
      smallestEffectiveIncrement: 0.1483878, largestEffectiveIncrement: 1.483878,
      recommendation: "finerThanNecessary", unavailableReason: null,
    },
    misclassification: {
      mean:10,partVariance:9,measurementVariance:4,lower:5,upper:14,toleranceWidth:9,
      method:"normalAdaptiveQuadrature",unavailableReason:null,
      probabilities:[
        {code:"trueGood",value:0.8609984280013174,unavailableReason:null},
        {code:"rejectedGood",value:0.11710100652467703,unavailableReason:null},
        {code:"acceptedBad",value:0.03971490259743071,unavailableReason:null},
        {code:"rejectGivenGood",value:0.13600606309643326,unavailableReason:null},
        {code:"acceptGivenBad",value:0.2857154924680069,unavailableReason:null},
      ],
    },
    comparisons: {
      bias: { factor:"operator",method:"mean",alpha:0.05,denominatorDf:12,center:10,criticalMethod:"studentT",calibrationSamples:0,
        unavailableReason:null,groups:[
          {level:"A",value:10,lower:9,upper:11,decision:"within"},
          {level:"B",value:12,lower:9,upper:11,decision:"above"},
        ] },
      testRetest: { factor:"operator",method:"variance",alpha:0.05,denominatorDf:8,center:1,criticalMethod:"jointHalton",calibrationSamples:65536,
        unavailableReason:null,groups:[
          {level:"A",value:0.8,lower:0.3,upper:2,decision:"within"},
          {level:"B",value:1.2,lower:0.3,upper:2,decision:"within"},
        ] },
    },
    linearity: {
        confidenceLevel:0.95, observations:18, unavailableReason:null,
        exclusions:[{rowId:"19",reason:"missing"}], warnings:["linearityRequiresIndependentRepeatedStandards"],
        statistics:[{code:"slope",value:0.1,unavailableReason:null},{code:"intercept",value:2,unavailableReason:null}],
        anova:[
          {source:"regression",degreesOfFreedom:1,sumSquares:12,meanSquare:12,fRatio:16,pValue:0.001},
          {source:"error",degreesOfFreedom:16,sumSquares:12,meanSquare:0.75,fRatio:null,pValue:null},
          {source:"total",degreesOfFreedom:17,sumSquares:24,meanSquare:null,fRatio:null,pValue:null},
        ],
        overallBias:{reference:null,observations:18,bias:3,standardError:0.28,degreesOfFreedom:17,tRatio:10.7,lower:2.4,upper:3.6,pValue:0.00001},
        averageBias:[0,10,20].map((x)=>({reference:x,observations:6,bias:2+0.1*x,standardError:0.365,degreesOfFreedom:5,tRatio:(2+0.1*x)/0.365,lower:1+0.1*x,upper:3+0.1*x,pValue:0.001})),
        points:[0,10,20].flatMap((x)=>[-1,0,1,-1,0,1].map((noise,i)=>({
          rowId:`${x}-${i}`,x,y:2+0.1*x+noise,group:"",fitted:2+0.1*x,lower:1.3+0.1*x,upper:2.7+0.1*x,
        }))),
    },
  };
}

export function MsaViewHarness({ locale="en", dark=false, dispersionType, study="typeI", method, persisted, chartSaveFailure, holdChartSave=false, advancedEmp=false, readOnly=false, holdProfiles=false, missingTolerance=false, boundaryIndices=false, nestedReport }: {
  locale?:string;dark?:boolean;dispersionType?:"range"|"standardDeviation";study?:MsaStudy;persisted?:MsaChartPreferences;
  chartSaveFailure?: "beforeUpdate" | "afterUpdate"; holdChartSave?: boolean;
  method?: MsaMethod;
  advancedEmp?: boolean;
  readOnly?: boolean;
  holdProfiles?: boolean;
  missingTolerance?: boolean;
  boundaryIndices?: boolean;
  nestedReport?: "balanced" | "unbalanced" | "zero" | "tiny" | "nonsignificant" | "noVariation";
}) {
  useEffect(()=>{document.documentElement.dataset.theme=dark?"dark":"light";void i18n.changeLanguage(locale);},[dark,locale]);
  let definition=createMsaDefinition({name:"Measurement",type:"continuous"});
  definition.study=study;definition.settings.referenceValue=10;definition.settings.tolerance=30;
  if(nestedReport==="nonsignificant") definition.settings.confidenceLevel=0.999;
  const gauge=!!dispersionType || ["crossed","advanced","expanded","destructive"].includes(study);
  if(gauge) {
    definition.study=dispersionType?"crossed":study;definition.settings.chartDispersionType=dispersionType ?? "standardDeviation";
    definition.settings.estimator=dispersionType==="range"?"averageRange":"reml";
    definition.roles.part={name:"Part",type:"nominal"};definition.roles.operator={name:"Operator",type:"nominal"};
    if(study==="destructive") definition.settings.model="nested";
    if(study==="expanded") definition.roles.third={name:"Third",type:"nominal"};
  }
  if (method) definition = withMsaMethod(definition, method);
  const [item,setItem]=useState(()=>({...createMsaDocument("msa-1","Reference gauge",{sourceDatasetId:"fixture",definition}),
    presentation:{schemaVersion:1 as const,layout:"msa-v1" as const,charts:persisted}}));
  const saveAttempt = useRef(0);
  const [attempts, setAttempts] = useState(0);
  const [finishSave, setFinishSave] = useState<(() => void) | null>(null);
  const [profileRequests,setProfileRequests] = useState(0);
  const [profileCancels,setProfileCancels] = useState(0);
  const [pendingProfiles,setPendingProfiles] = useState<{id:number;finish:()=>void}[]>([]);
  const profileSerial = useRef(0);
  const [sourceVersion,setSourceVersion] = useState(0);
  const dataset:DatasetMeta={id:"fixture",name:"Shareable reference",sourcePath:null,sourceType:"manual",rowCount:3,colCount:1,generation:0,createdAt:"now",updatedAt:`now-${sourceVersion}`};
  const runtime = useMemo(() => ({getDatasetGeneration:async()=>0,
    runMsaEmpShift:async(request:MsaEmpShiftRequest)=>{
      const id=++profileSerial.current;
      setProfileRequests((count)=>count+1);
      if (holdProfiles) await new Promise<void>((finish)=>setPendingProfiles((pending)=>[...pending,{id,finish}]));
      return shiftResponse(request);
    },
    cancelMsaEmpShift:async()=>{setProfileCancels((count)=>count+1);},
    runMsa:async(request: MsaRequest):Promise<MsaResponse>=>{
      const {definition,...identity}=request;
      return {...identity,study:definition.study,calculationMode:definition.settings.calculationMode,method:definition.settings.method,
        ...(nestedReport ? {nested:{
          dominantMeasurementSource:"reproducibility" as const,
          significanceLevel:nestedReport==="nonsignificant"?0.001:0.05,
          anova:{unavailableReason:nestedReport==="unbalanced"?"balancedReplicationRequired":null,
            rows:nestedReport==="unbalanced"?[]:[
              {source:"operator",sumSquares:300,degreesOfFreedom:1,meanSquare:300,fRatio:nestedReport==="noVariation"?null:37.5,denominatorSource:"part(operator)",denominatorDegreesOfFreedom:4,pValue:nestedReport==="noVariation"?null:0.003602232609103917,significant:nestedReport==="noVariation"?null:nestedReport!=="nonsignificant",unavailableReason:nestedReport==="noVariation"?"zeroDenominator":null},
              {source:"part(operator)",sumSquares:32,degreesOfFreedom:4,meanSquare:8,fRatio:nestedReport==="zero"||nestedReport==="noVariation"?null:16,denominatorSource:"repeatability",denominatorDegreesOfFreedom:6,pValue:nestedReport==="zero"||nestedReport==="noVariation"?null:nestedReport==="tiny"?3.76008e-27:0.002357017909204498,significant:nestedReport==="zero"||nestedReport==="noVariation"?null:nestedReport!=="nonsignificant",unavailableReason:nestedReport==="zero"||nestedReport==="noVariation"?"zeroDenominator":null},
              {source:"repeatability",sumSquares:3,degreesOfFreedom:6,meanSquare:0.5,fRatio:null,denominatorSource:null,denominatorDegreesOfFreedom:null,pValue:null,significant:null,unavailableReason:null},
              {source:"totalVariation",sumSquares:335,degreesOfFreedom:11,meanSquare:null,fRatio:null,denominatorSource:null,denominatorDegreesOfFreedom:null,pValue:null,significant:null,unavailableReason:null},
            ].map((row)=>nestedReport==="noVariation"?{...row,sumSquares:0,meanSquare:row.meanSquare==null?null:0}:row)},
        }} : {}),
        ...(definition.study === "typeI" ? {typeI:{
          status:missingTolerance ? "notAssessed" as const : boundaryIndices ? "conditional" as const : "fail" as const,
          reason:missingTolerance ? "toleranceRequired" : null,
          criteria:{conditionalMinimum:1,passMinimum:1.33},
          trendSlope:1,trendLower:null,trendUpper:null,trendReason:"zeroResidualVariation",
          endpointChange:2,confidenceLevel:0.95,
          mean:11,reference:10,bias:1,standardDeviation:1,cg:missingTolerance?null:boundaryIndices?1.3299999:1,cgk:missingTolerance?null:boundaryIndices?1.3299999:2/3,
          qq:[{quantile:-0.869423773,value:10,rowId:"1"},{quantile:0,value:11,rowId:"2"},{quantile:0.869423773,value:12,rowId:"3"}],
          skewness:0,excessKurtosis:-1.5,distributionReason:null,
          recommendations:missingTolerance?["provideTolerance","reviewSequence"]:["reviewRepeatability","reviewBias","reviewSequence"],
        }} : {}),
        ...(advancedEmp && definition.settings.method === "emp" ? { empReports: empReportFixture() } : {}),
        ...(advancedEmp && definition.settings.method === "emp" ? {empShiftBasis:{
          token:`basis-${request.configRevision}-${sourceVersion}`,defaults:shiftSettings(),fitReused:request.configRevision>1,
        }} : {}),
        ...(definition.settings.method === "emp" ? { emp: {
          basis: "varianceComponents" as const, testRetestError: 1, probableError: 0.67449, degreesOfFreedom: null,
          intraclassNoBias: 0.81, intraclassWithBias: 0.65, intraclassWithInteraction: 0.6,
          biasImpact: 0.16, biasInteractionImpact: 0.21, potentialClass: 1, currentClass: 2,
        }} : {}),
        ...(gauge?{model:definition.settings.model}:{}),
        estimator:gauge ? definition.settings.estimator==="averageRange"?"averageRange":"boundedREML":"sampleStandardDeviation",observations:3,iterations:0,convergenceScore:null,
        metrics:definition.settings.method === "emp" ? [] : nestedReport ? [{code:"distinctCategories",value:nestedReport==="noVariation"?null:1,unavailableReason:nestedReport==="noVariation"?"zeroVariation":null}] : [{code:"mean",value:11,unavailableReason:null},{code:"bias",value:1,unavailableReason:null},{code:"cg",value:1,unavailableReason:null},{code:"cgk",value:2/3,unavailableReason:null}],
        components:nestedReport ? [
          {source:"repeatability",variance:1}, {source:"reproducibility",variance:4},
          {source:"partVariation",variance:9}, {source:"gaugeRR",variance:5}, {source:"totalVariation",variance:14},
        ].map(({source,variance:fixtureVariance})=>{
          const variance=nestedReport==="noVariation"?0:fixtureVariance;
          return {source,variance,standardDeviation:Math.sqrt(variance),studyVariation:6*Math.sqrt(variance),
            contributionPercent:nestedReport==="noVariation"?null:100*variance/14,studyPercent:nestedReport==="noVariation"?null:100*Math.sqrt(variance/14),
            tolerancePercent:missingTolerance?null:20*Math.sqrt(variance),boundary:variance===0};
        })
          :gauge?["repeatability","reproducibility","partVariation"].map((source,i)=>({source,variance:i+1,standardDeviation:i+1,studyVariation:i+1,contributionPercent:[10,20,70][i],studyPercent:[31.6,44.7,83.7][i],tolerancePercent:null,boundary:false})):[],
        agreements:study==="attribute"?[
          {comparison:"within:A",inspected:10,matched:8,agreement:0.8,lower:0.49,upper:0.94,kappa:null},
          {comparison:"reference:A",inspected:20,matched:16,agreement:0.8,lower:0.58,upper:0.92,kappa:0.6},
          {comparison:"betweenAllRaters",inspected:10,matched:7,agreement:0.7,lower:0.4,upper:0.89,kappa:null},
        ]:[],warnings:[],exclusions:[{rowId:"4",reason:"missing"}],
        charts:{
          gauge:gauge?{
            subgroups:(study==="expanded"?["C1","C2"]:[null]).flatMap((third)=>[
              {id:JSON.stringify(["A","P1",third]),partId:'[null,"P1"]',seriesId:JSON.stringify(["A",third]),operator:"A",part:"P1",third,count:3,mean:11,range:4,standardDeviation:2,
                observations:[{rowId:"1",value:9},{rowId:"2",value:11},{rowId:"3",value:13}]},
              {id:JSON.stringify(["A","P2",third]),partId:'[null,"P2"]',seriesId:JSON.stringify(["A",third]),operator:"A",part:"P2",third,count:1,mean:14,range:null,standardDeviation:null,
                observations:[{rowId:"5",value:14}]},
            ]),
            nestedParts:study==="destructive",interactionSupported:study!=="destructive",
            meanCenter:12.5,dispersionCenter:dispersionType==="range"?4:2,
            facetCenters:(study==="expanded"?["C1","C2"]:[null]).map((third)=>({third,mean:12.5,dispersion:dispersionType==="range"?4:2})),
            operatorMeans:(study==="expanded"?["C1","C2"]:[null]).map((third)=>({operator:"A",third,mean:11.75,count:4})),
            meanLimits:null,dispersionLimits:null,limitsUnavailableReason:"singletonLimits",
          }:null,
          confusion:study==="attribute"?[{operator:"A",reference:"pass",rating:"pass",count:16},{operator:"A",reference:"pass",rating:"fail",count:4}]:[],
          histogram:!gauge&&study==="typeI"?{bins:[{lower:10,upper:11,count:1},{lower:11,upper:12,count:2}],mean:11,reference:10}:null,
          stability:study==="stability"?{
            individuals:[{rowId:"1",x:2,y:10,group:"individuals",fitted:11,lower:8,upper:14},{rowId:"2",x:10,y:12,group:"individuals",fitted:11,lower:8,upper:14},{rowId:"3",x:11,y:11,group:"individuals",fitted:11,lower:8,upper:14}],
            movingRanges:[{rowId:"2",x:10,y:2,group:"movingRange",fitted:1.5,lower:0,upper:4.9005},{rowId:"3",x:11,y:1,group:"movingRange",fitted:1.5,lower:0,upper:4.9005}],
            individualLimits:{center:11,lower:7.01063829787234,upper:14.98936170212766},
            movingRangeLimits:{center:1.5,lower:0,upper:4.9005},limitsUnavailableReason:null,
          }:null,
        },
        dispersion:gauge ? {chartType:dispersionType??"standardDeviation",average:dispersionType==="range"?4:2,subgroups:[
          {operator:"A",part:"P1",third:null,count:3,value:dispersionType==="range"?4:2,unavailableReason:null},
          {operator:"A",part:"P2",third:null,count:1,value:null,unavailableReason:"singletonSubgroup"},
        ]}:null,
        points:[10,11,12].map((y,i)=>({rowId:String(i+1),x:i+1,y:study==="linearityBias"?y-10:y,group:"measurements",fitted:study==="linearityBias"?i+1:10,lower:study==="linearityBias"?i:7,upper:study==="linearityBias"?i+2:13})),
      };
    }}), [advancedEmp, study, holdProfiles, sourceVersion, missingTolerance, boundaryIndices, nestedReport]);
  return <div style={{width:"100%",minWidth:0}} lang={locale}><AnalysisView item={item} dataset={dataset}
    onDefinitionChange={readOnly ? undefined : async (patch) => {
      const attempt = ++saveAttempt.current;
      setAttempts(attempt);
      if (holdChartSave) await new Promise<void>((resolve) => setFinishSave(() => resolve));
      if (attempt === 1 && chartSaveFailure === "beforeUpdate") throw new Error("project_catalog_session_stale");
      if (patch.presentation?.layout === "msa-v1") setItem({ ...item, presentation: patch.presentation });
      if (patch.definition?.kind === "msa") setItem({...item,definition:patch.definition,configRevision:patch.configRevision ?? item.configRevision+1});
      if (attempt === 1 && chartSaveFailure === "afterUpdate") throw new Error("project_document_revision_conflict");
    }} runtime={runtime} /><output aria-label="Saved chart preferences">{JSON.stringify(item.presentation.charts)}</output>
    <output aria-label="Chart preference save attempts">{attempts}</output>
    <output aria-label="Saved EMP profiler settings" style={{overflowWrap:"anywhere"}}>{JSON.stringify(item.definition.settings.empReports?.shiftProfile)}</output>
    <output aria-label="Shift profile requests">{profileRequests}</output>
    <output aria-label="Shift profile cancellations">{profileCancels}</output>
    {holdProfiles && <button onClick={()=>setSourceVersion((version)=>version+1)}>Replace profiler dataset</button>}
    {pendingProfiles.map(({id,finish})=><button key={id} onClick={()=>{
      finish();setPendingProfiles((pending)=>pending.filter((profile)=>profile.id!==id));
    }}>Finish shift profile {id}</button>)}
    {finishSave && <button onClick={() => { finishSave(); setFinishSave(null); }}>Finish chart save</button>}
    </div>;
}

export function MsaGaugeDialogHarness({legacy=true, locale="en", dark=false, method="grr", newStudy=false, launcher, includeThird=true, empReports, typeICriteria, failFirstSave=false, closeOnSubmit=false}: {legacy?:boolean;locale?:string;dark?:boolean;method?:MsaMethod;newStudy?:boolean;launcher?:MsaLauncher;includeThird?:boolean;empReports?:MsaEmpReportSettings;typeICriteria?:MsaTypeICriteria;failFirstSave?:boolean;closeOnSubmit?:boolean}) {
  const [open,setOpen]=useState(true);
  const attempts=useRef(0);
  const [submitted,setSubmitted]=useState("");
  const [submittedDefinition,setSubmittedDefinition]=useState("");
  const [submittedLauncher,setSubmittedLauncher]=useState("");
  useEffect(() => { document.documentElement.dataset.theme=dark?"dark":"light";void i18n.changeLanguage(locale); }, [locale,dark]);
  dataService.getColumns=async()=>[["Measurement","DOUBLE"],["Standard","DOUBLE"],["Part","VARCHAR"],["Operator","VARCHAR"],...(includeThird ? [["Third","VARCHAR"] as [string,string]] : [])];
  dataService.getColumnDisplayProps=async()=>[];
  let definition=createMsaDefinition({name:"Measurement",type:"continuous"});
  definition.roles.part={name:"Part",type:"nominal"};definition.roles.operator={name:"Operator",type:"nominal"};
  if(legacy) {
    delete definition.settings.chartDispersionType;
    delete definition.settings.calculationMode;
  }
  else definition = withMsaMethod(definition, method);
  if (empReports) definition.settings.empReports = empReports;
  if (typeICriteria) definition.settings.typeICriteria = typeICriteria;
  const dataset:DatasetMeta={id:"gauge",name:"Gauge fixture",sourcePath:null,sourceType:"manual",rowCount:12,colCount:3,generation:0,createdAt:"now",updatedAt:"now"};
  return <>{open && <MsaDialog dataset={dataset} defaultName="Gauge" launcher={newStudy ? launcher : undefined}
    initialValue={newStudy ? undefined : {sourceDatasetId:"gauge",definition,launcher}}
    onCancel={()=>{}} onSubmit={async(_name,item)=>{
      if (failFirstSave && attempts.current++ === 0) throw new CommandExecutionError("execution_failed","Command handler failed",false,{cause:"MSA roles must reference distinct nonempty columns"});
      setSubmitted(JSON.stringify(item.definition.settings));setSubmittedDefinition(JSON.stringify(item.definition));setSubmittedLauncher(item.launcher ?? "");
      if(closeOnSubmit)setOpen(false);
    }}/>}
    <output aria-label="Submitted MSA" style={{overflowWrap:"anywhere"}}>{submitted}</output>
    <output aria-label="Submitted definition" style={{overflowWrap:"anywhere"}}>{submittedDefinition}</output>
    <output aria-label="Submitted launcher">{submittedLauncher}</output></>;
}

export function MsaAttributeDialogHarness({launcher}: {launcher?:MsaLauncher}) {
  useEffect(() => { void i18n.changeLanguage("en"); }, []);
  dataService.getColumns = async () => [["Rating", "VARCHAR"], ["Item", "VARCHAR"], ["Rater", "VARCHAR"]];
  dataService.getColumnDisplayProps = async () => [];
  const dataset: DatasetMeta = {
    id: "attribute", name: "Attribute fixture", sourcePath: null, sourceType: "manual",
    rowCount: 24, colCount: 3, generation: 0, createdAt: "now", updatedAt: "now",
  };
  return <MsaDialog dataset={dataset} defaultName="Attribute gauge" launcher={launcher} onCancel={() => {}} onSubmit={async () => {}} />;
}
