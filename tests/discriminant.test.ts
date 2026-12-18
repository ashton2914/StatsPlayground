import assert from "node:assert/strict";
import {createDiscriminantDefinition,isDiscriminantDefinition,isDiscriminantResponse,type DiscriminantRequest} from "@/types/discriminant";
const definition=createDiscriminantDefinition([{name:"A",columnId:"a",type:"continuous"},{name:"G",columnId:"g",type:"nominal"}]);
assert.ok(isDiscriminantDefinition(definition));
for(const patch of [{group:definition.predictors[0]},{method:"nearest"},{priors:{type:"custom",probabilitiesByGroup:{A:0.6,B:0.8}}}])
  assert.equal(isDiscriminantDefinition({...definition,...patch}),false);
const request:DiscriminantRequest={analysisKind:"discriminant",analysisId:"a",datasetId:"d",configRevision:1,generation:0,requestFingerprint:"f",definition};
const metrics={matrix:[[2,0],[0,2]],accuracy:1,byClass:[1,1]};
const result={groups:["A","B"],counts:[2,2],means:[[0],[1]],priors:[0.5,0.5],excluded:0,eigenvalues:[1],
  constants:[0,0],linear:[[0],[1]],precision:[[[1]],[[1]]],training:metrics,validation:null,validationError:"Too few rows",
  rows:[0,0,1,1].map((truth,i)=>({id:String(i),truth,predicted:truth,posterior:truth?[0,1]:[1,0],validated:null,validationPosterior:null,values:[truth],scores:[truth],tie:false}))};
assert.ok(isDiscriminantResponse({...request,result},request));
for(const patch of [{groups:["A","A"]},{rows:result.rows.map(row=>({...row,posterior:[1]}))},{validation:metrics}])
  assert.equal(isDiscriminantResponse({...request,result:{...result,...patch}},request),false);
