import assert from "node:assert/strict";
import { validateServerConnection } from "../src/utils/serverConnectionValidation";
import { sameServerConnectionDefinition } from "../src/utils/serverConnectionDefaults";

const definition = {
  connector: "postgresql" as const, host: "fixture", port: 5432, database: "fixture",
  authenticationType: "usernamePassword" as const, tlsMode: "required" as const,
  connectTimeoutSeconds: 10,
};
assert.equal(validateServerConnection(definition, {
  username: "reader", password: "", profileId: "local", useStoredPassword: true,
}).password, undefined, "explicit stored-credential selection permits backend resolution");
assert.equal(validateServerConnection(definition, { username: "reader", password: "" }).password, "required");
const dsn = { ...definition, connector: "odbc" as const, host: "", port: 0, database: "",
  authenticationType: "windows" as const,
  odbcDsn: { name: "Measurements", scope: "system" as const, driver: "ODBC Driver 18 for SQL Server" },
};
assert.deepEqual(validateServerConnection(dsn, { username: "", password: "" }), {},
  "integrated DSN uses local DSN endpoint, not PostgreSQL required fields");
assert.ok(validateServerConnection({ ...dsn, odbcDsn: undefined }, { username: "", password: "" }).odbcDsn);
assert.ok(sameServerConnectionDefinition(dsn, {
  connectTimeoutSeconds: dsn.connectTimeoutSeconds, ...dsn,
  odbcDsn: { driver: dsn.odbcDsn.driver, scope: dsn.odbcDsn.scope, name: dsn.odbcDsn.name },
}), "portable project and local-profile JSON key order must not block relinking");
assert.equal(sameServerConnectionDefinition(dsn, { ...dsn, odbcDsn: { ...dsn.odbcDsn, driver: "different" } }), false);
console.log("profile credentials, legacy reentry and integrated DSN validation passed");
