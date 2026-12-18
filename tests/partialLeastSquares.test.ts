import assert from "node:assert/strict";
import { createPartialLeastSquaresDefinition, isPartialLeastSquaresDefinition, isPartialLeastSquaresResponse,
  type PartialLeastSquaresRequest } from "@/types/partialLeastSquares";
import { extractReportDependencies, formatReportEmbed } from "@/utils/reportParser";
const fields = ["X","Y"].map(name => ({name,columnId:name,type:"continuous" as const}));
const definition = createPartialLeastSquaresDefinition(fields);
assert.ok(isPartialLeastSquaresDefinition(definition));
for(const change of [{predictors:[fields[1]]},{responses:[{...fields[1],type:"nominal"}]},
  {validation:{type:"none"}},{components:{type:"fixed",count:2}},{algorithm:"simpls"}])
  assert.equal(isPartialLeastSquaresDefinition({...definition,...change}),false);
const request: PartialLeastSquaresRequest = { analysisKind:"partialLeastSquares",analysisId:"pls",datasetId:"data",generation:1,
  configRevision:1,requestFingerprint:"fingerprint",definition:{...definition,components:{type:"fixed",count:1},validation:{type:"none"}} };
const result = {rowIds:["1","2"],predictionIds:["3"],excluded:0,selected:1,validation:[],xMeans:[1],xScales:[1],
  yMeans:[1],yScales:[1],intercept:[0],coefficients:[[1]],vip:[1],weights:[[1]],xLoadings:[[1]],yLoadings:[[1]],
  scores:[[-1],[1]],explainedX:[100],explainedY:[100],observed:[[0],[2]],fitted:[[0],[2]],residuals:[[0],[0]],
  predictions:[[3]],rSquared:[1],rmse:[0]};
assert.ok(isPartialLeastSquaresResponse({...request,result},request));
for(const change of [{predictionIds:["1"]},{predictions:[]},{coefficients:[[1,1]]},{vip:[NaN]},{residuals:[[1]]}])
  assert.equal(isPartialLeastSquaresResponse({...request,result:{...result,...change}},request),false);
assert.equal(isPartialLeastSquaresResponse({...request,result,generation:2},request),false);
const dep={kind:request.analysisKind,documentId:"pls"};
assert.deepEqual(extractReportDependencies(formatReportEmbed(dep)),[dep]);
