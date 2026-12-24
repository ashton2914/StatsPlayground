import { useTranslation } from "react-i18next";
import type { EChartsOption } from "echarts";

import { AnalysisButton, AnalysisFrame, AnalysisGraph, AnalysisMethods, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import { Checkbox, NumberField, Select } from "@/components/ui";
import type { MsaResponse } from "@/types/msa";
import { isValidMsaEmpShiftSettings, type MsaEmpShiftAxis, type MsaEmpShiftBasis, type MsaEmpShiftRules, type MsaEmpShiftSettings } from "@/types/msaEmpShift";

import { MsaChart } from "./MsaChart";
import { useMsaEmpShiftProfiler, type MsaEmpShiftDependencies } from "./useMsaEmpShiftProfiler";

const AXES:MsaEmpShiftAxis[] = ["meanShift","shiftedPartSd","biasSd","repeatabilitySd","inControlPartSd"];
const RULES:(keyof MsaEmpShiftRules)[] = ["rule1","rule2","rule3","rule4","rule5","rule6","rule7","rule8"];

interface MsaEmpShiftProfilerProps {
  result:MsaResponse; basis:MsaEmpShiftBasis; settings:MsaEmpShiftSettings; sourceVersion:string;
  runtime?:Partial<MsaEmpShiftDependencies>; format:(value:number|null)=>string;
  onChange?:(settings:MsaEmpShiftSettings)=>void; onSave?:()=>void;
  saveStatus?:"saving"|"failed"; onRetry?:()=>void;
  defaultExpanded?:boolean;
}

export function MsaEmpShiftProfiler(props:MsaEmpShiftProfilerProps) {
  const {t}=useTranslation();
  return <AnalysisFrame title={t("msa.shift.title")} defaultExpanded={props.defaultExpanded ?? false}>
    <MsaEmpShiftProfilerControls {...props} />
  </AnalysisFrame>;
}

function MsaEmpShiftProfilerControls({result,basis,settings,sourceVersion,runtime,format,onChange,onSave,saveStatus,onRetry}:MsaEmpShiftProfilerProps) {
  const {t} = useTranslation();
  const label = (key:string)=>t(`msa.shift.${key}`);
  const state = useMsaEmpShiftProfiler({
    analysisKind:"msa",analysisId:result.analysisId,datasetId:result.datasetId,
    generation:result.generation,configRevision:result.configRevision,
    requestFingerprint:result.requestFingerprint,basisToken:basis.token,
  },settings,sourceVersion,runtime);
  const valid = isValidMsaEmpShiftSettings(settings);
  const disabled = saveStatus === "saving";
  const change = (patch:Partial<MsaEmpShiftSettings>)=>onChange?.({...settings,...patch});
  const curve = settings.curve;
  const option:EChartsOption|undefined = state.status === "success" && state.result.curve.length ? {
    animation:false,tooltip:{trigger:"axis"},legend:{data:[label("detection"),label("falseAlarm")]},
    grid:{left:55,right:20,top:45,bottom:55,containLabel:true},
    xAxis:{type:"value",name:curve ? label(curve.input) : "",nameLocation:"middle",nameGap:30},
    yAxis:{type:"value",min:0,max:1},
    series:[
      {name:label("detection"),type:"line",data:state.result.curve.map((p)=>[p.input,p.detection.probability])},
      {name:label("falseAlarm"),type:"line",lineStyle:{type:"dashed"},data:state.result.curve.map((p)=>[p.input,p.falseAlarm.probability])},
    ],
  } : undefined;
  return <AnalysisStack>
      <div className="sp-msa-grid">
        {AXES.map((key)=><NumberField key={key} label={label(key)} step="any"
          value={Number.isFinite(settings[key]) ? settings[key] : ""}
          min={key === "meanShift" ? undefined : 0} readOnly={!onChange} disabled={disabled}
          onValueChange={(value)=>change({[key]:value ?? NaN})} />)}
        {(["subgroupSize","subgroupCount"] as const).map((key)=><NumberField key={key} label={label(key)} min={1}
          max={key === "subgroupSize" ? 10000 : 256} step={1} readOnly={!onChange} disabled={disabled}
          value={Number.isFinite(settings[key]) ? settings[key] : ""} onValueChange={(value)=>change({[key]:value ?? NaN})} />)}
      </div>
      <div className="sp-msa-grid">
        {RULES.map((key,index)=>{
          const rule = settings.rules[key];
          const update = (patch:{enabled?:boolean;window?:number;threshold?:number;count?:number})=>
            change({rules:{...settings.rules,[key]:{...rule,...patch}}});
          return <AnalysisStack key={key}>
            <Checkbox checked={rule.enabled} disabled={!onChange || disabled}
              hint={t(`msa.shift.descriptions.${key}`,{...rule})}
              onChange={(event)=>update({enabled:event.target.checked})}>{t("msa.shift.rule",{number:index+1})}</Checkbox>
            {rule.enabled && <>
              {"window" in rule && <NumberField label={t("msa.shift.ruleWindow",{number:index+1})}
                value={Number.isFinite(rule.window) ? rule.window : ""} min={index === 3 ? 3 : index < 3 ? 2 : 1}
                max={256} step={1} readOnly={!onChange} disabled={disabled} onValueChange={(value)=>update({window:value ?? NaN})} />}
              {"count" in rule && <NumberField label={t("msa.shift.ruleCount",{number:index+1})}
                value={Number.isFinite(rule.count) ? rule.count : ""} min={1} max={rule.window} step={1}
                readOnly={!onChange} disabled={disabled} onValueChange={(value)=>update({count:value ?? NaN})} />}
              {"threshold" in rule && <NumberField label={t("msa.shift.ruleThreshold",{number:index+1})}
                value={Number.isFinite(rule.threshold) ? rule.threshold : ""} min={0} max={12} step="any"
                readOnly={!onChange} disabled={disabled} onValueChange={(value)=>update({threshold:value ?? NaN})} />}
            </>}
          </AnalysisStack>;
        })}
      </div>
      <Checkbox checked={!!curve} disabled={!onChange || disabled} onChange={(event)=>{
        if (event.target.checked) change({curve:{input:"meanShift",lower:-1,upper:1,points:9}});
        else {const next={...settings};delete next.curve;onChange?.(next);}
      }}>{label("curve")}</Checkbox>
      {curve && <div className="sp-msa-grid">
        <Select label={label("activeInput")} value={curve.input} disabled={!onChange || disabled}
          onChange={(event)=>{const axis=AXES.find((key)=>key===event.target.value);if(axis)change({curve:{...curve,input:axis}});}}>
          {AXES.map((axis)=><option key={axis} value={axis}>{label(axis)}</option>)}
        </Select>
        {(["lower","upper","points"] as const).map((key)=><NumberField key={key} label={label(`curve${key}`)}
          value={Number.isFinite(curve[key]) ? curve[key] : ""} readOnly={!onChange} disabled={disabled}
          min={key === "points" ? 2 : curve.input === "meanShift" ? undefined : 0}
          max={key === "points" ? 21 : undefined} step={key === "points" ? 1 : "any"}
          onValueChange={(value)=>change({curve:{...curve,[key]:value ?? NaN}})} />)}
      </div>}
      {!valid ? <AnalysisText role="alert">{label("invalidSettings")}</AnalysisText>
        : state.status === "error" ? <AnalysisText role="alert">{state.error}</AnalysisText>
        : state.status !== "success" ? <AnalysisText role="status">{label("running")}</AnalysisText> : <>
          <AnalysisTable title={label("probabilities")} columns={[
            {key:"metric",label:t("msa.metric"),rowHeader:true},{key:"value",label:t("msa.value"),numeric:true},
            {key:"uncertainty",label:label("standardError"),numeric:true},
          ]} rows={[
            {key:"detection",cells:[label("detection"),format(state.result.detection.probability),format(state.result.detection.standardError)]},
            {key:"falseAlarm",cells:[label("falseAlarm"),format(state.result.falseAlarm.probability),format(state.result.falseAlarm.standardError)]},
            {key:"sigma",cells:[label("chartSigma"),format(state.result.chartSigma),""]},
          ]} />
          <AnalysisText>{label(state.result.method)} · {label("paths")}: {state.result.paths} · {label("work")}: {state.result.work}</AnalysisText>
          <AnalysisText>{label("uncertainty")}</AnalysisText>
          {option && <AnalysisGraph title={label("curve")} graphRole="msa-emp-shift-curve"
            strategy={{mode:"custom",render:()=><MsaChart option={option} title={label("curve")} />}} />}
        </>}
      {onSave && <AnalysisButton onClick={onSave} disabled={!valid} pending={disabled}
        pendingLabel={label("saving")}>{label("save")}</AnalysisButton>}
      {saveStatus === "failed" && <>
        <AnalysisText role="alert">{label("saveFailed")}</AnalysisText>
        {onRetry && <AnalysisButton onClick={onRetry}>{label("retrySave")}</AnalysisButton>}
      </>}
      <AnalysisMethods>
        <AnalysisText>{label("assumptions")}</AnalysisText>
        <AnalysisText>{label("variance")}</AnalysisText>
      </AnalysisMethods>
    </AnalysisStack>;
}
