import assert from "node:assert/strict";
import { createProjectPersistenceCoordinator } from "@/projectPersistence/coordinator";
import { dataLinkService } from "@/services/dataLinkService";
import { useProjectStore } from "@/stores/useProjectStore";
import type { DataLinkRefreshOutcome } from "@/types/dataLink";

const expected: DataLinkRefreshOutcome = {
  tableId:"stable",status:"credential_required",rowsWritten:null,lastSuccessfulRefreshAt:null,
};
let sent = 0;
const queue = createProjectPersistenceCoordinator({
  projectId:"p",epoch:2,committedRevision:4,newOperationId:()=>"manual-refresh",
  now:Date.now,setTimer:setTimeout,clearTimer:t=>clearTimeout(t as ReturnType<typeof setTimeout>),
  async transport(operation, context) {
    sent++;
    assert.equal(operation.command, "refresh_project_data_link");
    assert.equal(context.expectedRevision, 4);
    const payload = operation.payload as {credentials:{password:string};request:{replaceModified:boolean}};
    assert.equal(payload.credentials.password, "manual-only");
    assert.equal(payload.request.replaceModified, true);
    throw expected;
  },
  async resolveOperation() {return {status:"cancelled",operationId:"manual-refresh",epoch:2,committedRevision:4};},
});
useProjectStore.setState({persistence:queue,readOnly:false});
const result = await dataLinkService.refreshSavedSnapshot({
  tableId:"stable",expectedProjectRevision:4,expectedLinkRevision:1,expectedGeneration:0,replaceModified:true,
}, {username:"reader",password:"manual-only"});
assert.deepEqual(result, expected, "desktop credential failures use localized structured outcomes after queue recovery");
assert.equal(sent, 1);
assert.equal(queue.snapshot().status, "saved");
useProjectStore.setState({persistence:null});
await queue.close();
console.log("DataLink manual refresh service tests passed");
