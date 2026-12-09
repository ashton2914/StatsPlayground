import assert from "node:assert/strict";
import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { dataLinkService } from "../src/services/dataLinkService";

const query = { version: 1 as const, sql: "SELECT $1::bigint AS id", parameters: [{ type: "int8" as const, value: "9007199254740993" }] };
const requests: string[] = [];
Object.defineProperty(globalThis, "window", { value: globalThis, configurable: true });
mockIPC((command, args) => {
  requests.push(command);
  assert.equal(command, "validate_postgres_query");
  assert.deepEqual(args?.query, query);
  return query;
});
try {
  const result = await dataLinkService.validatePostgresQuery(query);
  assert.deepEqual(result, query);
  assert.deepEqual(requests, ["validate_postgres_query"], "validation must not preview, connect or import");
} finally {
  clearMocks();
}
