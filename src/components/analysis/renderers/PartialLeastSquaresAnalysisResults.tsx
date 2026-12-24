import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { EChartsOption } from "echarts";
import { describeAnalysisDocument } from "@/components/analysis/analysisEditorRegistry";
import type { AnalysisKindViewProps } from "@/components/analysis/analysisViewRegistry";
import { AnalysisButton, AnalysisFrame, AnalysisGraph, AnalysisMethods, AnalysisShell, AnalysisStack, AnalysisText } from "@/components/analysis/presentation";
import { useAnalysisExecution } from "@/components/analysis/useAnalysisExecution";
import { MultivariateChart } from "@/components/multivariate/MultivariateChart";
import { MultivariateRowTable } from "@/components/multivariate/MultivariateRowTable";
import { Select } from "@/components/ui";
import { partialLeastSquaresService } from "@/services/partialLeastSquaresService";

export function PartialLeastSquaresAnalysisResults({ item, dataset, runtime, canEditInputs, onEditInputs, embedded = false }:
  AnalysisKindViewProps<"partialLeastSquares"> & { embedded?: boolean }) {
  const { t, i18n } = useTranslation();
  const [attempt, setAttempt] = useState(0);
  const [choice, setChoice] = useState(0);
  const dependencies = useMemo(() => ({ ...runtime,
    runPartialLeastSquares: (request: Parameters<typeof partialLeastSquaresService.run>[0]) =>
      (runtime?.runPartialLeastSquares ?? partialLeastSquaresService.run)(request),
  }), [runtime, attempt]);
  const state = useAnalysisExecution(item, dataset, dependencies);
  const r = state.status === "success" && state.analysisKind === "partialLeastSquares" ? state.result.result : null;
  const d = item.definition;
  const x = d.predictors.map(f => f.name), y = d.responses.map(f => f.name);
  const h = Math.min(choice,y.length-1);
  const fmt = new Intl.NumberFormat(i18n.language, { maximumSignificantDigits: 6 }).format;
  const label = (key:string) => t(`multivariate.pls.${key}`);
  const table = (key:string, headers:string[], names:string[], values:number[][]) =>
    <MultivariateRowTable title={label(key)} columns={headers.map((text,i) => ({key:String(i),label:text,rowHeader:i===0,numeric:i>0}))}
      rows={names.map((name,i) => ({key:String(i),cells:[name,...values[i].map(fmt)]}))} />;
  const plot = (key:string, option:EChartsOption) => <AnalysisGraph title={label(key)} graphRole={`pls-${key}`} strategy={{
    mode:"custom",render:() => <MultivariateChart title={label(key)} option={{
      grid:{left:16,right:24,bottom:30,top:24,containLabel:true}, tooltip:{trigger:"item"}, yAxis:{type:"value"}, ...option,
    }} />
  }} />;
  const scatter = (key:string, a:number[][], b:number[][]) => plot(key,{xAxis:{type:"value"},
    series:[{type:"scatter",symbolSize:6,data:a.map((row,i) => ({name:r?.rowIds[i],value:[row[h],b[i][h]]}))}]});
  const components = r?.explainedX.map((_,i)=>`LV${i+1}`) ?? [];
  const cv = r?.validation[(r?.selected ?? 1)-1];
  const variable = t("multivariate.pca.variable"), row = t("multivariate.pca.row");
  const content = !dataset ? <AnalysisText role="alert">{t("workspace.analysisSourceMissing")}</AnalysisText>
    : state.status === "error" ? <AnalysisFrame title={label("title")}>
      <AnalysisText role="alert">{state.error}</AnalysisText>
      <AnalysisButton onClick={() => setAttempt(a => a+1)}>{t("multivariate.retry")}</AnalysisButton>
    </AnalysisFrame>
    : !r ? <AnalysisText role="status">{t("multivariate.running")}</AnalysisText>
    : <AnalysisStack>
      <AnalysisFrame title={t("multivariate.summary")}>
        <AnalysisText>{t("multivariate.pls.summary",{selected:r.selected,n:r.rowIds.length,predicted:r.predictionIds.length,excluded:r.excluded})}</AnalysisText>
        <AnalysisText>{label(d.components.type)} · {label(d.validation.type)} {d.validation.type==="kFold" && `(${d.validation.folds}, ${label("seed")}: ${d.validation.seed})`}</AnalysisText>
        <AnalysisText>{!cv ? label("off") : d.components.type==="crossValidated" ? label("tuning") : label("heldOut")}</AnalysisText>
        {cv && <AnalysisText>{label(d.scaleY ? "standardized" : "original")}</AnalysisText>}
      </AnalysisFrame>
      {table("metrics",[variable,"R²","RMSE",...(cv?["RMSECV"]:[])],y,y.map((_,j)=>[r.rSquared[j],r.rmse[j],...(cv?[cv.rmse[j]]:[])]))}
      {cv && <>
        {table("validation",["LV","MSE",...y.map(name=>`RMSECV ${name}`)],r.validation.map(v=>String(v.count)),r.validation.map(v=>[v.mse,...v.rmse]))}
        {plot("curve",{xAxis:{type:"category",data:r.validation.map(v=>String(v.count))},series:[{type:"line",data:r.validation.map(v=>v.mse)}]})}
      </>}
      {table("coefficients",[variable,...y],[label("intercept"),...x],[r.intercept,...r.coefficients])}
      {table("preprocess",[variable,t("multivariate.pca.mean"),t("multivariate.pca.scale")],[...x,...y],
        [...r.xMeans,...r.yMeans].map((v,i)=>[v,i<x.length?r.xScales[i]:r.yScales[i-x.length]]))}
      {table("explained",["LV","X (%)","Y (%)"],components,r.explainedX.map((v,i)=>[v,r.explainedY[i]]))}
      {table("weights",[variable,"VIP",...components],x,r.weights.map((v,i)=>[r.vip[i],...v]))}
      {plot("vip",{xAxis:{type:"category",data:x,axisLabel:{rotate:35}},series:[{type:"bar",data:r.vip}]})}
      {table("loadings",[variable,...components],[...x,...y],[...r.xLoadings,...r.yLoadings])}
      {plot("loadingPlot",{xAxis:{type:"category",data:x},series:components.map((name,i)=>({type:"bar",name,data:r.xLoadings.map(v=>v[i])}))})}
      {table("scores",[row,...components],r.rowIds,r.scores)}
      {plot("scorePlot",{xAxis:{type:"category",data:r.rowIds},series:components.map((name,i)=>({type:"line",name,showSymbol:false,data:r.scores.map(v=>v[i])}))})}
      <Select label={label("responses")} value={h} onChange={e=>setChoice(Number(e.target.value))}>
        {y.map((name,i)=><option key={name} value={i}>{name}</option>)}
      </Select>
      {scatter("fitPlot",r.observed,r.fitted)}
      {scatter("residualPlot",r.fitted,r.residuals)}
      {plot("sequence",{xAxis:{type:"category",data:r.rowIds},series:[{type:"line",data:r.residuals.map(v=>v[h])}]})}
      {table("fit",[row,label("observed"),label("fitted"),label("residual"),...(cv?[label("heldOut")]:[])],r.rowIds,
        r.observed.map((v,i)=>[v[h],r.fitted[i][h],r.residuals[i][h],...(cv?[cv.predictions[i][h]]:[])]))}
      {r.predictionIds.length>0 && table("prediction",[row,...y],r.predictionIds,r.predictions)}
      <AnalysisMethods><AnalysisText>{label("notes")}</AnalysisText></AnalysisMethods>
    </AnalysisStack>;
  return embedded ? <AnalysisFrame title={item.name}>{content}</AnalysisFrame>
    : <AnalysisShell title={item.name} sourceName={dataset?.name ?? t("workspace.analysisSourceMissing")}
      summary={describeAnalysisDocument(item, dataset ?? null, t)} canEditInputs={!!canEditInputs && !!dataset} onEditInputs={onEditInputs}>{content}</AnalysisShell>;
}
