import assert from "node:assert/strict";
import {createFactorAnalysisDefinition,isFactorAnalysisDefinition,isFactorAnalysisResponse,type FactorAnalysisRequest} from "@/types/factorAnalysis";
const definition=createFactorAnalysisDefinition(["A","B","C"].map(name=>({name,columnId:name,type:"continuous"})));
assert.ok(isFactorAnalysisDefinition(definition));
for(const patch of [{rotation:"oblique"},{extraction:"pca"},{factorCount:2},{variables:definition.variables.slice(1)}])
  assert.equal(isFactorAnalysisDefinition({...definition,...patch}),false);
const q:FactorAnalysisRequest={analysisKind:"factorAnalysis",analysisId:"fa",datasetId:"d",generation:1,configRevision:1,requestFingerprint:"f",definition};
const loadings=[[0.7],[0.7],[0.7]],r=[[1,0.49,0.49],[0.49,1,0.49],[0.49,0.49,1]];
const result={totalRows:4,rowIds:["1","2","3","4"],iterations:10,converged:true,boundary:false,fit:null,df:0,eigenvalues:[1.98,0.51,0.51],
  loadings,unrotated:loadings,communalities:[0.49,0.49,0.49],uniqueness:[0.51,0.51,0.51],ss:[1.47],common:[100],total:[49],
  scoreCoefficients:loadings,scores:[[1],[0],[0],[-1]],reproduced:r,residual:r.map(row=>row.map(()=>0)),rmsResidual:0};
assert.ok(isFactorAnalysisResponse({...q,result},q));
for(const patch of [{scores:[[1]]},{loadings:[[1]]},{residual:[]},{fit:{statistic:1,pValue:0.2}}])
  assert.equal(isFactorAnalysisResponse({...q,result:{...result,...patch}},q),false);
assert.equal(isFactorAnalysisResponse({...q,result,generation:3},q),false);
