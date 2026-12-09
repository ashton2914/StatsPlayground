import assert from "node:assert/strict";

import { planContentRefresh, runContentRefresh } from "../src/components/directory/contentRefresh";
import type { ProjectTopology, ProjectTransformLink } from "../src/types/projectPersistence";

const link = (id: string, inputs: string[], outputTableId: string): ProjectTransformLink => ({
  id, name: id, inputs: inputs.map((tableId, index) => ({ tableId, role: String(index) })),
  outputTableId, operationKind: "test", revision: 1,
});
const topology: ProjectTopology = {
  epoch: 1, committedRevision: 1, diagnostics: [],
  tables: [],
  transforms: [
    link("last", ["joined", "unrelated-input"], "result"),
    link("join", ["right", "left", "left"], "joined"),
    link("right", ["source"], "right"),
    link("left", ["source"], "left"),
    link("independent", ["source"], "independent"),
    link("unrelated", ["external"], "unrelated-input"),
  ],
  ownedDocuments: [
    { id: "live-graph", name: "Graph", kind: "graph", tableId: "result", revision: 1 },
    { id: "live-tabulate", name: "Tabulate", kind: "tabulate", tableId: "independent", revision: 1 },
  ],
};

async function verify() {
  const plan = planContentRefresh(topology, "source");
  assert.equal(plan.isValid, true);
  assert.deepEqual(plan.transforms.map(({ id }) => id), ["right", "left", "independent", "join", "last"]);
  assert.equal(planContentRefresh({ ...topology, transforms: [link("cycle", ["source"], "source")] }, "source").isValid, false);

  const ran: string[] = [];
  const summary = await runContentRefresh(plan, async ({ id }) => {
    ran.push(id);
    if (id === "left") throw new Error("Output was edited");
  }, () => true);
  assert.deepEqual(ran, ["right", "left", "independent"]);
  assert.equal(summary.completed, 2);
  assert.deepEqual(summary.issues.map(({ name }) => name), ["left", "join", "last"]);
  assert.deepEqual(summary.documents.map(({ id }) => id), ["live-tabulate"]);

  let current = true;
  const stopped = await runContentRefresh(plan, async () => { current = false; }, () => current);
  assert.equal(stopped.completed, 1);
  console.log("Content refresh: dependencies, fork/join, failures, and project changes passed");
}
void verify().catch((error) => { console.error(error); process.exitCode = 1; });
