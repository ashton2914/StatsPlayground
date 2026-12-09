import { expect, test } from "@playwright/experimental-ct-react";
import { DataLinkHarness } from "./DataLinkHarness";
import type { OpenSavedDataLink } from "../src/components/dataLink/PostgresDataLinkDialog";

test("saving a named connection is offline and retains the reusable nonsecret settings", async ({ mount }) => {
  const component = await mount(<DataLinkHarness workspace />);
  await component.getByLabel("Connection name", { exact: true }).fill("Lab measurements");
  await component.getByRole("button", { name: "Save connection", exact: true }).click();
  await expect(component.getByLabel("Saved connection", { exact: true })).toContainText("Lab measurements");
  await expect(component.getByLabel("Connection calls")).toHaveText("0");
  await expect(component.getByLabel("Password", { exact: true })).toHaveValue("");
  await expect(component.getByLabel("Remember password on this Windows device", { exact: true })).not.toBeChecked();
});

test("ODBC uses DSN fields and never offers PostgreSQL SQL tools", async ({ mount }) => {
  const component = await mount(<DataLinkHarness workspace />);
  await component.getByLabel("Connector", { exact: true }).selectOption("odbc");
  await component.getByRole("button", { name: "Refresh DSNs", exact: true }).click();
  await component.getByLabel("Windows ODBC DSN", { exact: true }).selectOption('["system","Fixture DSN"]');
  await component.getByLabel("Authentication", { exact: true }).selectOption("windows");
  await expect(component.getByRole("button", { name: "Connect", exact: true })).toBeEnabled();
  await component.getByRole("button", { name: "Connect", exact: true }).click();
  await expect(component.getByLabel("Use custom SQL", { exact: true })).toHaveCount(0);
  await expect(component.getByRole("button", { name: "Add join", exact: true })).toHaveCount(0);
  await expect(component.getByLabel("Host", { exact: true })).toHaveCount(0);
  await expect(component.getByLabel("Password", { exact: true })).toHaveCount(0);
  await component.getByRole("button", { name: "Preview selected data", exact: true }).click();
  await expect(component.getByLabel("Preview selection")).toBeEmpty();
});

const portable: OpenSavedDataLink = {
  tableId: "fixture-table", tableName: "Measurements", revision: 1, generation: 1, refresh: true,
  link: {
    version: 1, name: "Portable measurements", importedGeneration: 1, username: "reader",
    connectionProfileId: "missing-local-profile",
    definition: { connector: "postgresql", host: "fixture-host", port: 5432, database: "measurements",
      authenticationType: "usernamePassword", tlsMode: "verifyFull", connectTimeoutSeconds: 10 },
    object: { catalog: "measurements", schema: "public", name: "samples", objectType: "table" },
  },
};

test("missing local profiles keep portable settings and allow manual reentry", async ({ mount }) => {
  const component = await mount(<DataLinkHarness saved={portable} />);
  await expect(component.getByText("This project keeps its embedded settings.", { exact: false })).toBeVisible();
  await component.getByLabel("Password", { exact: true }).fill("fixture-password");
  await component.getByRole("button", { name: "Reimport DataLink", exact: true }).click();
  await expect(component.getByLabel("Credential flags")).toContainText('"useStoredPassword":false,"hasPassword":true');
});

test("relinking requires a matching profile and explicit stored-password opt-in", async ({ mount }) => {
  const profile = { id: "matching-local-profile", revision: 1, name: "This device",
    definition: portable.link.definition, username: portable.link.username };
  const component = await mount(<DataLinkHarness saved={portable} localProfiles={[profile]} />);
  await component.getByLabel("Saved connection", { exact: true }).selectOption(profile.id);
  await expect(component.getByRole("button", { name: "Reimport DataLink", exact: true })).toBeDisabled();
  await component.getByLabel("Use Windows stored password", { exact: true }).check();
  await component.getByRole("button", { name: "Reimport DataLink", exact: true }).click();
  await expect(component.getByLabel("Credential flags")).toHaveText('{"profileId":"matching-local-profile","useStoredPassword":true,"hasPassword":false}');
});
