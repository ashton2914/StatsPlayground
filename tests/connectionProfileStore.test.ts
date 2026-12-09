import assert from "node:assert/strict";

import { dataLinkService } from "../src/services/dataLinkService";
import { useConnectionProfileStore } from "../src/stores/useConnectionProfileStore";
import type { ConnectionProfile } from "../src/types/dataLink";
import { createServerConnectionDefinition } from "../src/utils/serverConnectionDefaults";

let oldResolve!: (profiles: ConnectionProfile[]) => void;
let newResolve!: (profiles: ConnectionProfile[]) => void;
let call = 0;
const previous = dataLinkService.listConnectionProfiles;
const previousCapabilities = dataLinkService.connectionStorageCapabilities;
dataLinkService.listConnectionProfiles = () => new Promise((resolve) => {
  if (++call === 1) oldResolve = resolve; else newResolve = resolve;
});
dataLinkService.connectionStorageCapabilities = async () => true;
const profile: ConnectionProfile = {
  id: "fixture", revision: 1, name: "Latest", username: "reader",
  definition: createServerConnectionDefinition("postgresql", false),
};
try {
  const older = useConnectionProfileStore.getState().load();
  const newer = useConnectionProfileStore.getState().load();
  newResolve([profile]); await newer;
  oldResolve([]); await older;
  assert.equal(useConnectionProfileStore.getState().profiles[0]?.name, "Latest", "a delayed startup load must not erase a newer metadata load");
  assert.equal(useConnectionProfileStore.getState().windows, true);
} finally {
  dataLinkService.listConnectionProfiles = previous;
  dataLinkService.connectionStorageCapabilities = previousCapabilities;
}
console.log("connection profile store stale-load fence passed");
