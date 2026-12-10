import type { MsaEmpShiftSettings, MsaEmpShiftRequest, MsaEmpShiftResponse } from "../src/types/msaEmpShift";

export function shiftSettings(): MsaEmpShiftSettings {
  return {
    schemaVersion:1,meanShift:0,shiftedPartSd:3,biasSd:1,repeatabilitySd:1,inControlPartSd:3,
    subgroupSize:1,subgroupCount:10,
    rules:{
      rule1:{enabled:true,threshold:3},rule2:{enabled:false,window:9},rule3:{enabled:false,window:6},
      rule4:{enabled:false,window:14},rule5:{enabled:false,window:3,count:2,threshold:2},
      rule6:{enabled:false,window:5,count:4,threshold:1},rule7:{enabled:false,window:15,threshold:1},
      rule8:{enabled:false,window:8,threshold:1},
    },
  };
}

export function shiftResponse(request:MsaEmpShiftRequest):MsaEmpShiftResponse {
  return {...structuredClone(request),detection:{probability:0.2,standardError:0},
    falseAlarm:{probability:0.026672310491361827,standardError:0},chartSigma:3.3166247903554,
    method:"analytic",paths:0,batches:0,work:0,freshHistory:true,
    curve:request.settings.curve ? Array.from({length:request.settings.curve.points},(_,i)=>({
      input:request.settings.curve!.lower+i*(request.settings.curve!.upper-request.settings.curve!.lower)/(request.settings.curve!.points-1),
      detection:{probability:0.2,standardError:0},falseAlarm:{probability:0.026672310491361827,standardError:0},
      chartSigma:3.3166247903554,
    })) : []};
}
