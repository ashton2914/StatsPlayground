import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { describeAnalysisDocument } from "@/components/analysis/analysisEditorRegistry";
import type { AnalysisKindViewProps } from "@/components/analysis/analysisViewRegistry";
import { AnalysisButton, AnalysisFrame, AnalysisGraph, AnalysisMethods, AnalysisShell, AnalysisStack, AnalysisText } from "@/components/analysis/presentation";
import { useAnalysisExecution } from "@/components/analysis/useAnalysisExecution";
import { MultivariateChart } from "@/components/multivariate/MultivariateChart";
import { MultivariateRowTable } from "@/components/multivariate/MultivariateRowTable";
import { Select } from "@/components/ui";
import { discriminantService } from "@/services/discriminantService";
import type { Classification, DiscriminantMetrics } from "@/types/discriminant";

export function DiscriminantAnalysisResults({ item,dataset,runtime,canEditInputs,onEditInputs,embedded=false }:
  AnalysisKindViewProps<"discriminant"> & {embedded?:boolean}) {
  const {t,i18n}=useTranslation();
  const [attempt,setAttempt]=useState(0),[axes,setAxes]=useState([0,1]);
  const dependencies=useMemo(()=>({...runtime,runDiscriminant:(q:Parameters<typeof discriminantService.run>[0])=>
    (runtime?.runDiscriminant??discriminantService.run)(q)}),[runtime,attempt]);
  const state=useAnalysisExecution(item,dataset,dependencies);
  const r=state.status==="success" && state.analysisKind==="discriminant"?state.result.result:null;
  const label=(key:string)=>t(`multivariate.discriminant.${key}`);
  const fmt=new Intl.NumberFormat(i18n.language,{maximumSignificantDigits:6}).format;
  const pct=new Intl.NumberFormat(i18n.language,{style:"percent",maximumFractionDigits:2}).format;
  const d=item.definition, names=d.predictors.map(f=>f.name), groups=r?.groups??[], lda=d.method==="lda";
  const [x,y]=axes.every(i=>i<names.length)?axes:[0,1];
  const table=(title:string,headers:string[],rows:(string|number)[][])=><MultivariateRowTable title={title}
    columns={headers.map((text,i)=>({key:String(i),label:text,rowHeader:i===0}))}
    rows={rows.map((cells,i)=>({key:String(i),cells}))}/>;
  const metrics=(key:string,m:DiscriminantMetrics)=>table(label(key),[label("truth"),...groups,label("accuracy"),label("error")],
    m.matrix.map((row,i)=>[groups[i],...row,pct(m.byClass[i]),pct(1-m.byClass[i])]));
  const classifications=(title:string,rows:Classification[],cv=false)=>table(title,
    [t("multivariate.pca.row"),label("truth"),label("predicted"),...groups.map(g=>`P(${g})`)],
    rows.map(v=>[v.id,v.truth===null?"—":groups[v.truth],cv && v.validated!==null?groups[v.validated]:groups[v.predicted]+(v.tie?" *":""),
      ...(cv?v.validationPosterior??[]:v.posterior).map(fmt)]));
  const known=r?.rows.filter(v=>v.truth!==null)??[],unknown=r?.rows.filter(v=>v.truth===null)??[];
  const title=label(lda?"canonical":"probability");
  const content=!dataset?<AnalysisText role="alert">{t("workspace.analysisSourceMissing")}</AnalysisText>
    :state.status==="error"?<AnalysisFrame title={label("title")}><AnalysisText role="alert">{state.error}</AnalysisText>
      <AnalysisButton onClick={()=>setAttempt(a=>a+1)}>{t("multivariate.retry")}</AnalysisButton></AnalysisFrame>
    :!r?<AnalysisText role="status">{t("multivariate.running")}</AnalysisText>
    :<AnalysisStack>
      <AnalysisFrame title={t("multivariate.summary")}>
        <AnalysisText>{d.method.toUpperCase()} · {label(d.priors.type)} · {t(`multivariate.pls.${d.validation.type}`)}</AnalysisText>
        <AnalysisText>{t("multivariate.discriminant.summary",{n:known.length,excluded:r.excluded,unknown:unknown.length,accuracy:pct(r.training.accuracy),error:pct(1-r.training.accuracy)})}</AnalysisText>
        {r.validation && <AnalysisText>{label("cv")}: {label("accuracy")} {pct(r.validation.accuracy)}, {label("error")} {pct(1-r.validation.accuracy)}</AnalysisText>}
        {r.validationError && <AnalysisText role="alert">{t("multivariate.unavailable")}: {r.validationError}</AnalysisText>}
        {r.rows.some(v=>v.tie) && <AnalysisText>{label("tie")}</AnalysisText>}
      </AnalysisFrame>
      {table(label("means"),[label("group"),"N",label("priors"),...names],groups.map((g,i)=>[g,r.counts[i],fmt(r.priors[i]),...r.means[i].map(fmt)]))}
      {metrics("training",r.training)}
      {r.validation && metrics("cv",r.validation)}
      {!lda && names.length>1 && [x,y].map((axis,i)=><Select key={i} label={i?"Y":"X"} value={axis}
        onChange={e=>setAxes(i?[x,Number(e.target.value)]:[Number(e.target.value),y])}>
        {names.map((name,j)=><option key={j} value={j} disabled={j===(i?x:y)}>{name}</option>)}
      </Select>)}
      {lda && !r.eigenvalues.length?<AnalysisText>{t("multivariate.unavailable")}</AnalysisText>
        :<AnalysisGraph title={title} graphRole="discriminant-separation" strategy={{mode:"custom",render:()=>
          <MultivariateChart title={title} option={{
            legend:{type:"scroll"},grid:{top:66,left:38,right:36,bottom:48,containLabel:true},tooltip:{trigger:"item"},
            xAxis:{type:"value",name:lda?`LD1 (λ=${fmt(r.eigenvalues[0])})`:names[x],nameLocation:"middle",nameGap:26},
            yAxis:{type:"value",name:lda && r.eigenvalues.length>1?`LD2 (λ=${fmt(r.eigenvalues[1])})`:!lda && names.length>1?names[y]:"P(max)"},
            series:groups.map((name,j)=>({name,type:"scatter",data:r.rows.filter(v=>v.predicted===j).map(v=>({
              name:`${v.id} · ${pct(v.posterior[j])}`,symbolSize:5+8*v.posterior[j],
              value:lda?[v.scores[0],v.scores[1]??v.posterior[j]]:[v.values[x],v.values[y]??v.posterior[j]]
            }))}))
          }}/>}}/>}
      {classifications(label("classified"),known)}
      {r.validation && classifications(label("heldOut"),known,true)}
      {unknown.length>0 && classifications(t("multivariate.pls.prediction"),unknown)}
      {table(label("functions"),[label("group"),t("multivariate.pls.intercept"),...names],groups.map((g,i)=>[g,fmt(r.constants[i]),...r.linear[i].map(fmt)]))}
      {!lda && table(label("precision"),[label("group"),t("multivariate.pca.variable"),...names],r.precision.flatMap((m,i)=>m.map((row,j)=>[groups[i],names[j],...row.map(fmt)])))}
      <AnalysisMethods><AnalysisText>{label("notes")}</AnalysisText></AnalysisMethods>
    </AnalysisStack>;
  return embedded?<AnalysisFrame title={item.name}>{content}</AnalysisFrame>
    :<AnalysisShell title={item.name} sourceName={dataset?.name??t("workspace.analysisSourceMissing")} summary={describeAnalysisDocument(item,dataset??null,t)}
      canEditInputs={!!canEditInputs && !!dataset} onEditInputs={onEditInputs}>{content}</AnalysisShell>;
}
