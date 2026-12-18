import { isMultivariateField, multivariateKeys as keys, multivariateRecord as record, type MultivariateField } from "./multivariate";

export type ValidationDefinition = {type:"none"} | {type:"leaveOneOut"} | {type:"kFold"; folds:number; seed:number};
export interface PartialLeastSquaresDefinition {
  kind:"partialLeastSquares"; algorithm:"nipals"; predictors:MultivariateField[]; responses:MultivariateField[];
  scaleX:boolean; scaleY:boolean; validation:ValidationDefinition;
  components:{type:"fixed";count:number} | {type:"crossValidated";maxCount:number};
}
export interface PartialLeastSquaresPresentation { schemaVersion:1; layout:"partial-least-squares-v1" }
export interface PartialLeastSquaresRequest {
  analysisKind:"partialLeastSquares"; analysisId:string; datasetId:string; generation:number;
  configRevision:number; requestFingerprint:string; definition:PartialLeastSquaresDefinition;
}
export interface PartialLeastSquaresResult {
  rowIds:string[]; predictionIds:string[]; excluded:number; selected:number;
  validation:{count:number;mse:number;rmse:number[];predictions:number[][]}[];
  xMeans:number[]; xScales:number[]; yMeans:number[]; yScales:number[];
  intercept:number[]; coefficients:number[][]; vip:number[]; weights:number[][]; xLoadings:number[][]; yLoadings:number[][];
  scores:number[][]; explainedX:number[]; explainedY:number[]; observed:number[][]; fitted:number[][]; residuals:number[][];
  predictions:number[][]; rSquared:number[]; rmse:number[];
}
export interface PartialLeastSquaresResponse extends Omit<PartialLeastSquaresRequest,"definition"> { result:PartialLeastSquaresResult }
export function createPartialLeastSquaresDefinition(fields:MultivariateField[]):PartialLeastSquaresDefinition {
  return {kind:"partialLeastSquares",algorithm:"nipals",predictors:fields.slice(0,1),responses:fields.slice(1,2),
    scaleX:true,scaleY:true,components:{type:"crossValidated",maxCount:1},validation:{type:"kFold",folds:5,seed:1729}};
}
const integer=(x:unknown,min:number,max:number):x is number=>typeof x==="number" && Number.isInteger(x) && x>=min && x<=max;
export function isValidationDefinition(v:unknown):v is ValidationDefinition {
  return record(v) && (v.type==="kFold" ? keys(v,["type","folds","seed"]) && integer(v.folds,2,100000) && integer(v.seed,0,4294967295)
    : keys(v,["type"]) && (v.type==="none" || v.type==="leaveOneOut"));
}
export function isPartialLeastSquaresDefinition(d:unknown):d is PartialLeastSquaresDefinition {
  if(!record(d) || !keys(d,["kind","algorithm","predictors","responses","scaleX","scaleY","validation","components"])
    || d.kind!=="partialLeastSquares" || d.algorithm!=="nipals" || typeof d.scaleX!=="boolean" || typeof d.scaleY!=="boolean"
    || !Array.isArray(d.predictors) || !Array.isArray(d.responses) || !d.predictors.length || !d.responses.length
    || !isValidationDefinition(d.validation) || !record(d.components)) return false;
  const fields=[...d.predictors,...d.responses],c=d.components;
  return fields.length<=64 && fields.every(f=>isMultivariateField(f) && f.type==="continuous")
    && new Set(fields.map(f=>f.columnId)).size===fields.length && new Set(fields.map(f=>f.name)).size===fields.length
    && (c.type==="fixed" ? keys(c,["type","count"]) && integer(c.count,1,d.predictors.length)
      : c.type==="crossValidated" && d.validation.type!=="none" && keys(c,["type","maxCount"]) && integer(c.maxCount,1,d.predictors.length));
}
export function isPartialLeastSquaresResponse(v:unknown,request:PartialLeastSquaresRequest):v is PartialLeastSquaresResponse {
  if(!record(v) || v.analysisKind!==request.analysisKind || v.analysisId!==request.analysisId || v.datasetId!==request.datasetId
    || v.generation!==request.generation || v.configRevision!==request.configRevision || v.requestFingerprint!==request.requestFingerprint
    || !record(v.result)) return false;
  const r=v.result,d=request.definition,p=d.predictors.length,q=d.responses.length;
  const max=d.components.type==="fixed"?d.components.count:d.components.maxCount;
  if(!integer(r.selected,1,max) || (d.components.type==="fixed" && r.selected!==max)
    || !Array.isArray(r.rowIds) || !Array.isArray(r.predictionIds) || !integer(r.excluded,0,100000)) return false;
  const ids=[...r.rowIds,...r.predictionIds], n=r.rowIds.length, k=r.selected;
  const vec=(a:unknown,length:number):a is number[]=>Array.isArray(a) && a.length===length && a.every(Number.isFinite);
  const mat=(a:unknown,height:number,width:number)=>Array.isArray(a) && a.length===height && a.every(row=>vec(row,width));
  return n>max && ids.length+r.excluded<=100000 && ids.every(id=>typeof id==="string" && id.trim()) && new Set(ids).size===ids.length
    && vec(r.xMeans,p) && vec(r.xScales,p) && r.xScales.every(x=>x>0) && vec(r.yMeans,q) && vec(r.yScales,q) && r.yScales.every(x=>x>0)
    && vec(r.intercept,q) && mat(r.coefficients,p,q) && vec(r.vip,p) && mat(r.weights,p,k) && mat(r.xLoadings,p,k)
    && mat(r.yLoadings,q,k) && mat(r.scores,n,k) && vec(r.explainedX,k) && vec(r.explainedY,k)
    && [r.observed,r.fitted,r.residuals].every(m=>mat(m,n,q)) && mat(r.predictions,r.predictionIds.length,q)
    && vec(r.rSquared,q) && vec(r.rmse,q) && Array.isArray(r.validation) && r.validation.length===(d.validation.type==="none"?0:max)
    && r.validation.every((a,i)=>record(a) && a.count===i+1 && typeof a.mse==="number" && Number.isFinite(a.mse) && a.mse>=0
      && vec(a.rmse,q) && mat(a.predictions,n,q));
}
