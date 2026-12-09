import assert from "node:assert/strict";
import { createDataLinkRefreshStore } from "@/stores/useDataLinkRefreshStore";

let release!: () => void;
let calls = 0;
const owner = {};
let current: object | null = owner;
const execute = async (command: {type: string}, _actor: unknown, observer?: {onProgress?: (p: {percent?: number}) => void}) => {
  calls++;
  if (command.type === "dataLink.list") return {data:{items:[{tableId:"a",linkRevision:2,generation:3}],projectRevision:4}};
  observer?.onProgress?.({percent:50});
  await new Promise<void>(resolve => {release = resolve;});
  return {data:{outcomes:[{tableId:"a",status:"refreshed",rowsWritten:2,lastSuccessfulRefreshAt:"2026-12-09T05:00:00Z"}]}};
};
const store = createDataLinkRefreshStore({execute: execute as never,cancel:()=>true}, () => current);
const first = store.getState().run();
await new Promise(resolve => setTimeout(resolve, 0));
await store.getState().run();
assert.equal(calls, 2, "duplicate clicks must not enqueue another batch");
assert.equal(store.getState().progress, 50);
release();
await first;
assert.equal(store.getState().busy, false);
assert.equal(store.getState().outcomes[0].status, "refreshed");
store.getState().reset();
assert.deepEqual(store.getState().outcomes, [], "project switch clears completed results synchronously");

const switched = store.getState().run();
await new Promise(resolve => setTimeout(resolve, 0));
current = {};
release();
assert.deepEqual(await switched, [], "old project result must not trigger credential entry in the new project");
assert.deepEqual(store.getState().outcomes, []);
assert.equal(store.getState().busy, false);
console.log("DataLink refresh store tests passed");
