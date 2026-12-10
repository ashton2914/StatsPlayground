import assert from "node:assert/strict";

import { isValidMsaEmpShiftSettings } from "../src/types/msaEmpShift";
import { shiftSettings, shiftResponse as response } from "./msaEmpShiftFixture";
import { createMsaEmpShiftController, msaEmpShiftResponseMatches } from "../src/components/analysis/renderers/useMsaEmpShiftProfiler";
import type { MsaEmpShiftRequest, MsaEmpShiftResponse } from "../src/types/msaEmpShift";

assert.equal(isValidMsaEmpShiftSettings(shiftSettings()), true, "valid persisted profiler settings");
for (const patch of [
  {schemaVersion:2},{subgroupSize:0},{subgroupCount:257},{subgroupSize:1.5},
  {meanShift:NaN},{shiftedPartSd:-1},{biasSd:Infinity},{unknown:true},{rules:{}},
  {inControlPartSd:0,biasSd:0,repeatabilitySd:0},
  {curve:{input:"biasSd",lower:-1,upper:1,points:3}},
  {curve:{input:"meanShift",lower:1,upper:-1,points:3}},
  {curve:{input:"meanShift",lower:0,upper:1,points:22}},
]) assert.equal(isValidMsaEmpShiftSettings({...shiftSettings(),...patch}),false,JSON.stringify(patch));
for (const rule of ["rule1","rule2","rule3","rule4","rule5","rule6","rule7","rule8"] as const) {
  const valid = shiftSettings();
  const invalid = {...valid,rules:{...valid.rules,[rule]:{...valid.rules[rule],enabled:"true"}}};
  assert.equal(isValidMsaEmpShiftSettings(invalid),false,`${rule} enabled must be boolean`);
}
const invalidCount = shiftSettings();
invalidCount.rules.rule5.count=4;
assert.equal(isValidMsaEmpShiftSettings(invalidCount),false,"a count cannot exceed its full window");
const excessive = shiftSettings();
excessive.rules.rule2.enabled=true;excessive.subgroupCount=256;
assert.equal(isValidMsaEmpShiftSettings(excessive),false,"never silently reduce paths to fit work budget");
const curve = {...shiftSettings(),curve:{input:"meanShift" as const,lower:-1,upper:1,points:3}};
assert.equal(isValidMsaEmpShiftSettings(curve),true);
console.log("EMP profiler strict settings and work validation passed");

function request(id:string):MsaEmpShiftRequest {
  return {identity:{analysisKind:"msa",analysisId:"analysis",datasetId:"dataset",generation:1,
    configRevision:2,requestFingerprint:"definition",basisToken:"server",profileRequestId:id},settings:shiftSettings()};
}
assert.equal(msaEmpShiftResponseMatches(response(request("valid")),request("valid")),true);
for (const key of ["analysisKind","analysisId","datasetId","generation","configRevision","requestFingerprint","basisToken","profileRequestId"]) {
  const wrong = JSON.parse(JSON.stringify(response(request("valid"))));
  wrong.identity[key] = typeof wrong.identity[key] === "number" ? 999 : "wrong";
  assert.equal(msaEmpShiftResponseMatches(wrong,request("valid")),false,`full ${key} fence`);
}
const wrongSettings = response(request("valid"));
wrongSettings.settings.meanShift=4;
assert.equal(msaEmpShiftResponseMatches(wrongSettings,request("valid")),false,"response must echo the requested profiler inputs");

let currentKey = "first:dataset-version-1";
const pending = new Map<string,(result:MsaEmpShiftResponse)=>void>();
const cancelled:string[]=[];
const controller = createMsaEmpShiftController({
  getCurrentKey:()=>currentKey,
  runMsaEmpShift:(req)=>new Promise((resolve)=>{pending.set(req.identity.profileRequestId,resolve);}),
  cancelMsaEmpShift:async(identity)=>{cancelled.push(identity.profileRequestId);},
});
const first = controller.run(request("first"),currentKey);
assert.equal(controller.getState().status,"loading");
currentKey = "second:dataset-version-1";
const second = controller.run(request("second"),currentKey);
pending.get("first")!(response(request("first")));await first;
assert.equal(controller.getState().status,"loading","obsolete responses cannot replace a newer request");
pending.get("second")!(response(request("second")));await second;
assert.equal(controller.getState().status,"success");
assert.deepEqual(cancelled,["first"],"rapid edits cancel the old fenced request");
const third = controller.run(request("third"),currentKey);
currentKey = "second:dataset-version-2";
pending.get("third")!(response(request("third")));await third;
assert.notEqual(controller.getState().status,"success","dataset update version also invalidates the response");
currentKey = "new-analysis";
const fourth = controller.run(request("fourth"),currentKey);
controller.cancel();
pending.get("fourth")!(response(request("fourth")));await fourth;
assert.equal(controller.getState().status,"idle","navigation/cancellation rejects late completion");
const bad = controller.run(request("bad"),currentKey);
pending.get("bad")!(response(request("another-request")));await bad;
assert.equal(controller.getState().status,"error","bad IPC identities are visible errors, not silently trusted estimates");
controller.cancel();
const mutable = request("mutable");
const frozen = controller.run(mutable,currentKey);
mutable.settings.meanShift=50;
pending.get("mutable")!(response(request("mutable")));await frozen;
assert.equal(controller.getState().status,"success","input edits cannot mutate an already submitted request's comparison fence");
controller.cancel();
console.log("EMP profiler request, dataset-version, navigation and response fences passed");
