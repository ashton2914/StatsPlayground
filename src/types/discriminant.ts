import { isMultivariateField, multivariateKeys as keys, multivariateRecord as record, type MultivariateField } from "./multivariate";
import { isValidationDefinition, type ValidationDefinition } from "./partialLeastSquares";

export interface DiscriminantDefinition {
  kind:"discriminant"; group:MultivariateField; predictors:MultivariateField[]; method:"lda"|"qda";
  priors:{type:"equal"}|{type:"empirical"}|{type:"custom";probabilitiesByGroup:Record<string,number>};
  validation:ValidationDefinition;
}
export interface DiscriminantPresentation {schemaVersion:1;layout:"discriminant-v1"}
export interface DiscriminantRequest {
  analysisKind:"discriminant";analysisId:string;datasetId:string;generation:number;configRevision:number;
  requestFingerprint:string;definition:DiscriminantDefinition;
}
export interface DiscriminantMetrics {matrix:number[][];accuracy:number;byClass:number[]}
export interface Classification {
  id:string; truth:number|null; predicted:number; posterior:number[]; validated:number|null;
  validationPosterior:number[]|null; values:number[]; scores:number[]; tie:boolean;
}
export interface DiscriminantResponse extends Omit<DiscriminantRequest,"definition"> {
  result:{groups:string[]; counts:number[]; means:number[][]; priors:number[]; excluded:number;
    constants:number[];linear:number[][];precision:number[][][];eigenvalues:number[];
    training:DiscriminantMetrics;validation:DiscriminantMetrics|null;validationError:string|null;rows:Classification[]};
}
export function createDiscriminantDefinition(fields:MultivariateField[]):DiscriminantDefinition {
  return {kind:"discriminant",group:fields.find(f=>f.type!=="continuous") ?? {type:"nominal",name:"",columnId:""},
    predictors:fields.filter(f=>f.type==="continuous").slice(0,1),method:"lda",priors:{type:"equal"},validation:{type:"leaveOneOut"}};
}
const probability=(x:unknown):x is number=>typeof x==="number" && x>=0 && x<=1;
const normalized=(a:number[])=>a.every(probability) && Math.abs(a.reduce((s,v)=>s+v,0)-1)<=1e-10;
export function isDiscriminantDefinition(d:unknown):d is DiscriminantDefinition {
  if(!record(d) || !keys(d,["kind","group","predictors","method","priors","validation"]) || d.kind!=="discriminant"
    || !isMultivariateField(d.group) || d.group.type==="continuous" || !Array.isArray(d.predictors) || d.predictors.length<1
    || d.predictors.length>63 || !d.predictors.every(f=>isMultivariateField(f) && f.type==="continuous")
    || (d.method!=="lda" && d.method!=="qda") || !record(d.priors) || !isValidationDefinition(d.validation))return false;
  const fields=[d.group,...d.predictors], priors=d.priors;
  if(new Set(fields.map(f=>f.columnId)).size!==fields.length || new Set(fields.map(f=>f.name)).size!==fields.length)return false;
  if(priors.type!=="custom")return keys(priors,["type"]) && (priors.type==="equal" || priors.type==="empirical");
  if(!keys(priors,["type","probabilitiesByGroup"]) || !record(priors.probabilitiesByGroup))return false;
  const values=Object.values(priors.probabilitiesByGroup);
  return values.length>=2 && values.length<=64 && Object.keys(priors.probabilitiesByGroup).every(k=>k.trim())
    && values.every(probability) && values.every(x=>x>0) && normalized(values);
}
export function isDiscriminantResponse(v:unknown,q:DiscriminantRequest):v is DiscriminantResponse{
  if(!record(v) || v.analysisKind!==q.analysisKind || v.analysisId!==q.analysisId || v.datasetId!==q.datasetId
    || v.generation!==q.generation || v.configRevision!==q.configRevision || v.requestFingerprint!==q.requestFingerprint || !record(v.result))return false;
  const r=v.result,p=q.definition.predictors.length;
  if(!Array.isArray(r.groups) || !r.groups.every(s=>typeof s==="string" && s.trim()) || new Set(r.groups).size!==r.groups.length)return false;
  const g=r.groups.length;
  const index=(x:unknown):x is number=>typeof x==="number" && Number.isInteger(x) && x>=0 && x<g;
  const vec=(a:unknown,n:number):a is number[]=>Array.isArray(a) && a.length===n && a.every(Number.isFinite);
  const mat=(a:unknown,n:number,m:number)=>Array.isArray(a) && a.length===n && a.every(row=>vec(row,m));
  const metrics=(a:unknown)=>record(a) && mat(a.matrix,g,g) && probability(a.accuracy) && vec(a.byClass,g) && a.byClass.every(probability);
  if(g<2 || g>64 || !vec(r.counts,g) || !r.counts.every(x=>Number.isInteger(x)&&x>0) || !mat(r.means,g,p)
    || !vec(r.priors,g) || !normalized(r.priors) || !vec(r.constants,g) || !mat(r.linear,g,p)
    || !Array.isArray(r.precision) || r.precision.length!==g || !r.precision.every(m=>mat(m,p,p))
    || !Array.isArray(r.eigenvalues) || r.eigenvalues.length>Math.min(2,p,g-1) || !r.eigenvalues.every(Number.isFinite)
    || !metrics(r.training) || !Number.isSafeInteger(r.excluded) || !Array.isArray(r.rows))return false;
  const axes=r.eigenvalues.length,cv=r.validation!==null,requested=q.definition.validation.type!=="none";
  if(cv ? !requested || !metrics(r.validation) || r.validationError!==null
    : requested ? typeof r.validationError!=="string" || !r.validationError.trim() : r.validationError!==null)return false;
  const ids=new Set<string>(),counts=Array<number>(g).fill(0);
  for(const row of r.rows){
    if(!record(row) || typeof row.id!=="string" || !row.id.trim() || ids.has(row.id) || !index(row.predicted)
      || !vec(row.posterior,g) || !normalized(row.posterior) || !vec(row.values,p) || !vec(row.scores,axes) || typeof row.tie!=="boolean")return false;
    ids.add(row.id);
    if(row.truth!==null){if(!index(row.truth))return false;counts[row.truth]++;}
    if(cv && row.truth!==null ? !index(row.validated) || !vec(row.validationPosterior,g) || !normalized(row.validationPosterior)
      : row.validated!==null || row.validationPosterior!==null)return false;
  }
  return r.counts.every((n,i)=>counts[i]===n);
}
