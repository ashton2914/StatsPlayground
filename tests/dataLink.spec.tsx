import { expect, test } from "@playwright/experimental-ct-react";

import { DataLinkHarness } from "./DataLinkHarness";

test("SQL edits preserve the builder and require an explicit preview", async ({ mount }) => {
  const component = await mount(<DataLinkHarness />);
  await component.getByLabel("Password", { exact: true }).fill("temporary-secret");
  await component.getByRole("button", { name: "Connect", exact: true }).click();
  await component.getByRole("checkbox", { name: "order_id", exact: true }).check();
  await component.getByRole("button", { name: "Add filter", exact: true }).click();
  await component.getByLabel("Filter value", { exact: true }).fill("40");
  const showGenerated = component.getByRole("button", { name: "Show generated SQL", exact: true });
  const hideGenerated = component.getByRole("button", { name: "Hide generated SQL", exact: true });
  const generatedSql = component.getByLabel("Generated PostgreSQL SQL", { exact: true });
  await expect(generatedSql).toBeHidden();
  await showGenerated.click();
  await expect(generatedSql).toContainText('SELECT "order_id"');
  await expect(component.getByText("Preview-only wrapper", { exact: true })).toBeVisible();
  await expect(hideGenerated).toHaveAttribute("aria-expanded", "true");
  await hideGenerated.press("Space");
  await expect(generatedSql).toBeHidden();
  await expect(component.getByText("Preview-only wrapper", { exact: true })).toBeHidden();
  await expect(showGenerated).toHaveAttribute("aria-expanded", "false");
  await showGenerated.click();
  await expect(generatedSql).toBeVisible();
  await hideGenerated.click();
  await expect(generatedSql).toBeHidden();
  await component.getByLabel("Use custom SQL", { exact: true }).check();
  await component.getByRole("textbox", { name: "PostgreSQL SQL", exact: true }).fill("SELECT $1::bigint AS order_id");
  await expect(component.getByLabel("Preview selection")).not.toContainText("customQuery");
  await component.getByRole("button", { name: "Add parameter", exact: true }).click();
  await component.getByLabel("Parameter 1 type").selectOption("int8");
  await component.getByLabel("Parameter 1 value").fill("9007199254740993");
  await component.getByRole("button", { name: "Validate SQL", exact: true }).click();
  await expect(component.getByText("SQL is valid. No query was executed.", { exact: true })).toBeVisible();
  await expect(component.getByLabel("Preview selection")).not.toContainText("customQuery");
  const importButton = component.getByRole("button", { name: "Import selected (1)", exact: true });
  await expect(importButton).toBeDisabled();
  await component.getByRole("button", { name: "Preview selected data", exact: true }).click();
  await expect(importButton).toBeEnabled();
  await expect(component.getByLabel("Preview selection")).toContainText('"parameters":[{"type":"int8","value":"9007199254740993"}]');
  await component.getByRole("textbox", { name: "PostgreSQL SQL", exact: true }).fill("SELECT 2 AS order_id");
  await expect(importButton).toBeDisabled();
  await component.getByLabel("Use custom SQL", { exact: true }).uncheck();
  await expect(component.getByLabel("Filter value", { exact: true })).toHaveValue("40");
});

test("invalid saved SQL keeps the edit and reports failure without saving", async ({ mount }) => {
  const component = await mount(<DataLinkHarness saved={{ ...saved, refresh: false }} />);
  await component.getByLabel("Use custom SQL", { exact: true }).check();
  const editor = component.getByRole("textbox", { name: "PostgreSQL SQL", exact: true });
  await editor.fill("DELETE FROM private");
  await component.getByRole("button", { name: "Save DataLink", exact: true }).click();
  await expect(component.getByRole("alert")).toContainText("Invalid PostgreSQL query syntax");
  await expect(editor).toHaveValue("DELETE FROM private");
  await expect(component.getByLabel("Saved link")).toBeEmpty();
  await expect(component.getByLabel("Preview calls")).toHaveText("0");
});

test("workspace restores custom SQL and its inactive draft across view switches", async ({ mount }) => {
  const component = await mount(<DataLinkHarness workspace />);
  const connect = async () => {
    await component.getByLabel("Password", { exact: true }).fill("temporary-secret");
    await component.getByRole("button", { name: "Connect", exact: true }).click();
  };
  await connect();
  await component.getByLabel("Use custom SQL", { exact: true }).check();
  await component.getByRole("textbox", { name: "PostgreSQL SQL", exact: true }).fill("SELECT 17 AS id");
  await component.getByLabel("Use custom SQL", { exact: true }).uncheck();
  const switchView = component.getByRole("button", { name: "Switch workspace view" });
  await switchView.click();
  await switchView.click();
  await connect();
  await expect(component.getByLabel("Use custom SQL", { exact: true })).not.toBeChecked();
  await component.getByLabel("Use custom SQL", { exact: true }).check();
  await expect(component.getByRole("textbox", { name: "PostgreSQL SQL", exact: true })).toHaveValue("SELECT 17 AS id");
  await expect(component.getByLabel("Preview calls")).toHaveText("0");
});

test("saved custom SQL can be validated and saved without connecting or executing", async ({ mount }) => {
  const component = await mount(<DataLinkHarness saved={{ ...saved, refresh: false }} />);
  await component.getByLabel("Use custom SQL", { exact: true }).check();
  await component.getByRole("textbox", { name: "PostgreSQL SQL", exact: true }).fill("SELECT 7 AS order_id");
  await component.getByRole("button", { name: "Save DataLink", exact: true }).click();
  await expect(component.getByLabel("Saved link")).toContainText('"customQuery":{"version":1,"sql":"SELECT 7 AS order_id","parameters":[]}');
  await expect(component.getByLabel("Connection calls")).toHaveText("0");
  await expect(component.getByLabel("Preview calls")).toHaveText("0");
});

test("toggling custom SQL preserves a disconnected legacy all-column link", async ({ mount }) => {
  const component = await mount(<DataLinkHarness saved={{ ...saved, refresh: false }} />);
  await component.getByLabel("Use custom SQL", { exact: true }).check();
  await component.getByRole("textbox", { name: "PostgreSQL SQL", exact: true }).fill("SELECT 7 AS order_id");
  await component.getByLabel("Use custom SQL", { exact: true }).uncheck();
  await component.getByRole("button", { name: "Save DataLink", exact: true }).click();
  await expect(component.getByLabel("Saved link")).not.toBeEmpty();
  await expect(component.getByLabel("Saved link")).not.toContainText('"selection"');
  await expect(component.getByLabel("Connection calls")).toHaveText("0");
  await expect(component.getByLabel("Preview calls")).toHaveText("0");
});

test("disabling saved custom SQL persists the retained builder without executing", async ({ mount }) => {
  const component = await mount(<DataLinkHarness saved={{
    ...saved, refresh: false, link: {
      ...saved.link, object: {
        ...saved.link.object, selection: {
          columns: ["order_id"], filters: [{ column: "order_id", operator: "atLeast", value: "40" }],
          customQuery: { version: 1, sql: "SELECT 7 AS order_id", parameters: [] },
        },
      },
    },
  }} />);
  await component.getByLabel("Use custom SQL", { exact: true }).uncheck();
  await component.getByRole("button", { name: "Save DataLink", exact: true }).click();
  await expect(component.getByLabel("Saved link")).toContainText('"filters":[{"column":"order_id","operator":"atLeast","value":"40"}]');
  await expect(component.getByLabel("Saved link")).not.toContainText('"customQuery"');
  await expect(component.getByLabel("Connection calls")).toHaveText("0");
  await expect(component.getByLabel("Preview calls")).toHaveText("0");
});

for (const language of ["en", "zh-CN"]) {
  test(`custom SQL remains usable in a constrained ${language} view`, async ({ mount, page }, testInfo) => {
    await page.setViewportSize({ width: 560, height: 600 });
    const component = await mount(<DataLinkHarness language={language} saved={{ ...saved, refresh: false }} />);
    if (language === "en") await page.evaluate(() => document.documentElement.setAttribute("data-theme", "dark"));
    await component.getByLabel(language === "en" ? "Use custom SQL" : "使用自定义 SQL", { exact: true }).check();
    const sql = component.getByRole("textbox", { name: "PostgreSQL SQL", exact: true });
    await sql.fill("SELECT 'A long but readable result value' AS measurement_name");
    await sql.scrollIntoViewIfNeeded();
    await expect(sql).toBeInViewport();
    const bounds = await sql.boundingBox();
    expect(bounds!.width).toBeGreaterThan(150);
    expect(bounds!.x + bounds!.width).toBeLessThanOrEqual(560);
    const inputBackground = await component.locator(".postgres-connection-grid select").first()
      .evaluate((element) => getComputedStyle(element).backgroundColor);
    await expect(sql).toHaveCSS("background-color", inputBackground);
    await page.screenshot({ path: testInfo.outputPath(`sql-${language}.png`) });
  });
}

test("previews and imports the same PostgreSQL selection", async ({ mount }) => {
  const component = await mount(<DataLinkHarness />);
  await expect(component.getByLabel("Connector", { exact: true })).toHaveValue("postgresql");
  await expect(component.getByRole("button", { name: "MySQL" })).toHaveCount(0);
  await component.getByLabel("Password", { exact: true }).fill("temporary-secret");
  await component.getByRole("button", { name: "Connect", exact: true }).click();
  await component.getByRole("checkbox", { name: "order_id" }).check();
  const importButton = component.getByRole("button", { name: "Import selected (1)", exact: true });
  await expect(importButton).toBeDisabled();
  await expect(component.getByText("42", { exact: true })).toBeVisible();
  await expect(component.getByRole("button", { name: "Preview selected data" })).toHaveCount(0);
  await component.getByRole("button", { name: "Add filter" }).click();
  await component.getByLabel("Filter value").fill("40");
  await component.getByLabel("Comparison").selectOption("atLeast");
  await expect(component.getByText("42", { exact: true })).toBeVisible();
  await expect(importButton).toBeEnabled();
  await component.getByLabel("Filter value").fill("41");
  await expect(importButton).toBeDisabled();
  await importButton.click();
  await expect(component.getByLabel("Imported selection")).toHaveText(
    '{"columns":["order_id"],"filters":[{"column":"order_id","operator":"atLeast","value":"41"}]}',
  );
});

test("PostgreSQL validates connection parameters", async ({ mount }) => {
  const component = await mount(<DataLinkHarness />);
  const connectButton = component.getByRole("button", { name: "Connect", exact: true });
  const password = component.getByLabel("Password", { exact: true });
  await expect(connectButton).toBeDisabled();
  await expect(password).toHaveAttribute("aria-invalid", "true");
  await expect(password).toHaveAttribute("placeholder", "Password is required.");
  await expect(password).toHaveAccessibleDescription("Password is required.");
  await password.fill("temporary-secret");
  await expect(connectButton).toBeEnabled();
  const cases = [
    ["Host", "", "localhost", "Host is required."],
    ["Host", "   ", "localhost", "Host is required."],
    ["Database", "   ", "statsplayground_test", "Database is required."],
    ["Username", "   ", "stats_reader", "Username is required."],
    ["Password", "", "temporary-secret", "Password is required."],
    ["Port", "", "5432", "Enter a whole number from 1 to 65535."],
    ["Port", "65536", "65535", "Enter a whole number from 1 to 65535."],
    ["Port", "1.5", "1", "Enter a whole number from 1 to 65535."],
    ["Timeout (seconds)", "0", "10", "Enter a whole number from 1 to 300 seconds."],
    ["Timeout (seconds)", "301", "300", "Enter a whole number from 1 to 300 seconds."],
    ["Timeout (seconds)", "1.5", "1", "Enter a whole number from 1 to 300 seconds."],
  ];
  for (const [label, invalid, valid, hint] of cases) {
    const field = component.getByLabel(label, { exact: true });
    await field.fill(invalid);
    await expect(connectButton).toBeDisabled();
    await expect(field).toHaveAttribute("aria-invalid", "true");
    await expect(field).toHaveAccessibleDescription(hint);
    await expect(component.getByLabel("Connection calls")).toHaveText("0");
    await field.fill(valid);
    await expect(connectButton).toBeEnabled();
    await expect(field).not.toHaveAttribute("aria-invalid", "true");
  }
  await connectButton.click();
  await expect(component.getByText("Connected", { exact: true })).toBeVisible();
  await expect(component.getByLabel("Connection calls")).toHaveText("1");
  const connectionToggle = component.getByRole("button", { name: /Connection Connected/ });
  await connectionToggle.click();
  await connectButton.click();
  await expect(component.getByRole("checkbox", { name: "order_id" })).toBeVisible();
  await connectionToggle.click();
  await component.getByLabel("Host", { exact: true }).fill(" ");
  await expect(connectButton).toBeDisabled();
  await expect(component.getByRole("button", { name: "orders public" })).toHaveCount(0);
  await expect(component.getByText("Not connected", { exact: true })).toBeVisible();
});

test("localizes missing credentials and numeric validation in Chinese", async ({ mount }) => {
  const component = await mount(<DataLinkHarness language="zh-CN" />);
  const password = component.getByLabel("密码", { exact: true });
  await expect(password).toHaveAccessibleDescription("请填写密码。");
  await password.fill("temporary-secret");
  await component.getByLabel("端口", { exact: true }).fill("0");
  await expect(component.getByLabel("端口", { exact: true })).toHaveAccessibleDescription("请输入 1 至 65535 之间的整数。");
  await expect(component.getByRole("button", { name: "连接", exact: true })).toBeDisabled();
});

const saved = {
  tableId: "table-a", tableName: "Local data", revision: 2, generation: 4, refresh: true,
  link: {
    version: 1, name: "Source A", importedGeneration: 3, username: "stats_reader",
    definition: {
      connector: "postgresql", host: "localhost", port: 55432, database: "review",
      authenticationType: "usernamePassword", tlsMode: "disabled", connectTimeoutSeconds: 10,
    },
    object: { catalog: "review", schema: "public", name: "orders", objectType: "table" },
  },
} as const;

for (const language of ["en", "zh-CN"]) {
  test(`reimport credentials stay aligned in a compact ${language} dialog`, async ({ mount, page }, testInfo) => {
    await page.setViewportSize({ width: 420, height: 470 });
    if (language === "zh-CN") await page.evaluate(() => document.documentElement.setAttribute("data-theme", "dark"));
    const component = await mount(<DataLinkHarness language={language} saved={saved} />);
    const dialog = component.getByRole("dialog");
    const connection = dialog.getByRole("combobox", { name: language === "en" ? "Saved connection" : "已保存连接" });
    const password = dialog.getByLabel(language === "en" ? "Password" : "密码", { exact: true });
    const bounds = await dialog.boundingBox();
    const connectionBounds = await connection.boundingBox();
    const passwordBounds = await password.boundingBox();

    expect(connectionBounds!.width).toBeGreaterThan(270);
    expect(connectionBounds!.x).toBe(passwordBounds!.x);
    expect(connectionBounds!.width).toBe(passwordBounds!.width);
    expect(bounds!.x + bounds!.width).toBeLessThanOrEqual(420);
    await expect(dialog.getByText("Source A → Local data", { exact: true })).toBeVisible();
    const cancel = dialog.getByRole("button", { name: language === "en" ? "Cancel" : "取消", exact: true });
    await expect(cancel).toBeInViewport();
    const heading = dialog.getByRole("heading", { level: 2 });
    await expect(heading).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await expect(cancel).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(connection).toBeFocused();
    await dialog.screenshot({ path: testInfo.outputPath(`reimport-${language}.png`) });
  });
}

test("modified DataLink requires a deliberate choice and cancel leaves the table alone", async ({ mount }) => {
  const component = await mount(<DataLinkHarness saved={saved} />);
  await expect(component.getByRole("alert")).toContainText("This table has changed");
  await expect(component.getByRole("button", { name: "Replace current table" })).toBeDisabled();
  await component.getByRole("button", { name: "Cancel" }).click();
  await expect(component.getByLabel("Import request")).toBeEmpty();
});

test("reimport to a new table preserves the modified table", async ({ mount }) => {
  const component = await mount(<DataLinkHarness saved={saved} />);
  await component.getByLabel("Password", { exact: true }).fill("temporary-secret");
  await component.getByRole("button", { name: "Import into a new table" }).click();
  await expect(component.getByLabel("Import request")).toHaveText('{"target":"Local data_2","options":{"linkName":"Local data_2"}}');
});

test("confirmed reimport carries the observed table and DataLink revisions", async ({ mount }) => {
  const component = await mount(<DataLinkHarness saved={saved} />);
  await component.getByLabel("Password", { exact: true }).fill("temporary-secret");
  await component.getByRole("button", { name: "Replace current table" }).click();
  await expect(component.getByLabel("Import request")).toHaveText(
    '{"command":"refresh_project_data_link","request":{"tableId":"table-a","expectedProjectRevision":10,"expectedLinkRevision":2,"expectedGeneration":4,"replaceModified":true}}',
  );
});

test("invalid refresh credentials do not submit a table replacement", async ({ mount }) => {
  const component = await mount(<DataLinkHarness saved={saved} />);
  const password = component.getByLabel("Password", { exact: true });
  await password.fill("wrong-fixture-password");
  await component.getByRole("button", { name: "Replace current table" }).click();
  await expect(component.getByRole("alert").last()).toHaveText("PostgreSQL authentication failed");
  await expect(component.getByLabel("Import request")).toBeEmpty();
  await password.fill("temporary-secret");
  await component.getByRole("button", { name: "Replace current table" }).click();
  await expect(component.getByLabel("Import request")).not.toBeEmpty();
});

for (const viewport of [{ width: 1100, height: 700 }, { width: 820, height: 540 }, { width: 560, height: 600 }]) {
  test(`DataLink keeps a readable preview at ${viewport.width}x${viewport.height}`, async ({ mount, page }, testInfo) => {
    await page.setViewportSize(viewport);
    const component = await mount(<DataLinkHarness wide />);
    await component.getByLabel("Password", { exact: true }).fill("temporary-secret");
    await component.getByRole("button", { name: "Connect", exact: true }).click();
    await component.getByRole("button", { name: "orders public" }).click();
    await component.getByRole("button", { name: "Select all", exact: true }).click();
    for (let i = 0; i < 4; i++) {
      await component.getByRole("button", { name: "Add filter", exact: true }).click();
      await component.getByLabel("Filter value").last().fill("42");
    }
    const table = component.locator(".datalink-table-wrap");
    await expect(table.locator("tbody tr")).toHaveCount(100);
    expect((await table.boundingBox())!.height).toBeGreaterThanOrEqual(180);
    expect(await table.evaluate((element) => element.scrollHeight > element.clientHeight)).toBe(true);
    await table.scrollIntoViewIfNeeded();
    await expect(table.locator("tbody tr").first()).toBeInViewport();
    await component.locator(".postgres-datalink-dialog").screenshot({ path: testInfo.outputPath("preview.png") });
    const selection = component.getByRole("group", { name: "Columns to import" });
    expect(await selection.evaluate((element) => element.scrollHeight > element.clientHeight)).toBe(true);
    await selection.getByRole("checkbox").last().scrollIntoViewIfNeeded();
    await expect(selection.getByRole("checkbox").last()).toBeInViewport();
    await component.getByRole("button", { name: "Import selected (1)", exact: true }).scrollIntoViewIfNeeded();
    await expect(component.getByRole("button", { name: "Import selected (1)", exact: true })).toBeInViewport();
  });
}


test("workspace keeps incomplete connection fields when switching views", async ({ mount }) => {
  const component = await mount(<DataLinkHarness workspace />);
  await expect(component.getByRole("heading", { name: "DataLink 1" })).toBeVisible();
  await expect(component.getByRole("dialog")).toHaveCount(0);
  const settings = component.getByRole("region", { name: "Connection", exact: true });
  const host = settings.getByLabel("Host", { exact: true });
  const port = settings.getByLabel("Port", { exact: true });
  const password = settings.getByLabel("Password", { exact: true });
  await host.fill("db.");
  await port.fill("-");
  await password.fill("temporary-secret");
  const switchView = component.getByRole("button", { name: "Switch workspace view" });
  await switchView.click();
  await expect(host).toHaveCount(0);
  await switchView.click();
  await expect(host).toHaveValue("db.");
  await expect(port).toHaveValue("-");
  await expect(password).toHaveValue("");
});

test("connect opens the object browser and restores column selections and filters on reconnect", async ({ mount }) => {
  const component = await mount(<DataLinkHarness workspace />);
  const settings = component.getByRole("region", { name: "Connection", exact: true });
  const connect = async () => {
    await settings.getByLabel("Password", { exact: true }).fill("temporary-secret");
    await settings.getByRole("button", { name: "Connect", exact: true }).click();
  };
  const objects = component.getByRole("region", { name: "Objects" });
  const results = component.getByRole("main");
  await expect(settings.getByRole("button", { name: "Connect", exact: true })).toHaveCount(1);
  await expect(component.getByLabel("TLS mode")).toHaveValue("disabled");
  await connect();
  await expect(objects.getByRole("button", { name: /orders public/ })).toBeVisible();
  await expect(objects.getByRole("button", { name: /customers reporting/ })).toBeVisible();
  await expect(settings.getByRole("button", { name: "orders public" })).toHaveCount(0);
  await expect(component.getByLabel("Connection calls")).toHaveText("1");
  await component.getByRole("checkbox", { name: "order_id" }).check();
  await results.getByRole("button", { name: "Add filter" }).click();
  await results.getByLabel("Filter value").fill("41");
  await expect(component.getByRole("main").getByText("42", { exact: true })).toBeVisible();
  await results.getByLabel("Target dataset name").fill("Draft output");
  const switchView = component.getByRole("button", { name: "Switch workspace view" });
  await switchView.click();
  await switchView.click();
  await connect();
  await expect(component.getByRole("checkbox", { name: "order_id" })).toBeChecked();
  await expect(results.getByLabel("Filter value")).toHaveValue("41");
  await expect(component.getByRole("main").getByText("42", { exact: true })).toBeVisible();
  await expect(results.getByLabel("Target dataset name")).toHaveValue("Draft output");
});

test("only checked columns add objects to the import and switching objects keeps their selections", async ({ mount }) => {
  const component = await mount(<DataLinkHarness workspace />);
  await component.getByLabel("Password", { exact: true }).fill("temporary-secret");
  await component.getByRole("button", { name: "Connect", exact: true }).click();
  const objects = component.getByRole("region", { name: "Objects" });
  const orders = objects.getByRole("button", { name: /orders public/ });
  const customers = objects.getByRole("button", { name: /customers reporting/ });
  const column = component.getByRole("checkbox", { name: "order_id" });
  const search = objects.getByRole("searchbox", { name: "Find a table or view" });
  await search.fill("reporting.custom");
  await expect(customers).toBeVisible();
  await expect(orders).toHaveCount(0);
  await search.clear();
  await expect(objects.getByRole("checkbox")).toHaveCount(0);
  await expect(column).not.toBeChecked();
  await expect(component.getByRole("button", { name: "Import selected (0)" })).toBeDisabled();
  await column.check();
  await customers.click();
  await expect(column).not.toBeChecked();
  await column.check();
  await expect(component.getByRole("button", { name: "Import selected (2)" })).toBeDisabled();
  await orders.click();
  await expect(column).toBeChecked();
  await expect(component.getByRole("main").getByText("42", { exact: true })).toBeVisible();
  await column.uncheck();
  await customers.click();
  await expect(column).toBeChecked();
  await component.getByRole("button", { name: "Import selected (1)" }).click();
  await expect(component.getByLabel("Import request")).toHaveText(
    '{"target":"customers","options":{"linkName":"PostgreSQL · reporting.customers","sourceDraftId":"test-draft"}}',
  );
});

test("preserves legacy object opt-in without queuing a previously unchecked object", async ({ mount }) => {
  const component = await mount(<DataLinkHarness workspace initialObjects={{
    '["sales","public","orders","table"]': { selected: true },
    '["sales","reporting","customers","table"]': {
      selected: false,
      selection: { columns: ["order_id"], filters: [{ column: "order_id", operator: "equals", value: "42" }] },
    },
  }} />);
  await component.getByLabel("Password", { exact: true }).fill("temporary-secret");
  await component.getByRole("button", { name: "Connect", exact: true }).click();
  const column = component.getByRole("checkbox", { name: "order_id" });
  await expect(column).toBeChecked();
  await component.getByRole("button", { name: "customers reporting" }).click();
  await expect(column).not.toBeChecked();
  await expect(component.getByLabel("Filter value")).toHaveValue("42");
  await expect(component.getByRole("button", { name: "Import selected (1)" })).toBeDisabled();
});

test("shows a Chinese column browser in dark mode with keyboard selection", async ({ mount, page }, testInfo) => {
  await page.setViewportSize({ width: 900, height: 600 });
  await page.evaluate(() => document.documentElement.setAttribute("data-theme", "dark"));
  const component = await mount(<DataLinkHarness language="zh-CN" wide />);
  await component.getByLabel("密码", { exact: true }).fill("temporary-secret");
  await component.getByRole("button", { name: "连接", exact: true }).click();
  const column = component.getByRole("checkbox", { name: "order_id" });
  await column.focus();
  await page.keyboard.press("Space");
  await expect(column).toBeChecked();
  await expect(component.getByRole("columnheader", { name: "order_id" })).toBeVisible();
  await expect(component.getByRole("columnheader")).toHaveCount(1);
  await component.locator(".postgres-datalink-dialog").screenshot({ path: testInfo.outputPath("dark-chinese-preview.png") });
});

test("a slow response cannot replace a newer selection", async ({ mount }) => {
  const component = await mount(<DataLinkHarness wide previewRace />);
  await component.getByLabel("Password", { exact: true }).fill("temporary-secret");
  await component.getByRole("button", { name: "Connect", exact: true }).click();
  await component.getByRole("checkbox", { name: "order_id", exact: true }).check();
  await expect(component.getByLabel("Preview requests")).toHaveText("1");
  await component.getByRole("checkbox", { name: "Measurement channel 1 (mAh)", exact: true }).check();
  await expect(component.getByRole("columnheader")).toHaveCount(2);
  await expect(component.getByLabel("Finished previews")).toHaveText("2");
  await expect(component.getByRole("columnheader")).toHaveCount(2);
  await component.getByRole("button", { name: "Clear selection", exact: true }).click();
  await expect(component.getByRole("table")).toHaveCount(0);
  await expect(component.getByRole("button", { name: "Import selected (0)" })).toBeDisabled();
});

test("workspace restores joined-only projections but requires a fresh preview before import", async ({ mount }) => {
  const component = await mount(<DataLinkHarness workspace />);
  const settings = component.getByRole("region", { name: "Connection", exact: true });
  const connect = async () => {
    await settings.getByLabel("Password", { exact: true }).fill("temporary-secret");
    await settings.getByRole("button", { name: "Connect", exact: true }).click();
  };
  await connect();
  await component.getByRole("button", { name: "Add join", exact: true }).click();
  await component.getByLabel("Joined table or view", { exact: true }).selectOption('["sales","reporting","customers"]');
  await component.getByLabel("Join type", { exact: true }).selectOption("left");
  await component.getByLabel("Base column", { exact: true }).selectOption("order_id");
  await component.getByLabel("Joined column", { exact: true }).selectOption("order_id");
  await component.locator(".postgres-join-output").getByRole("checkbox").check();
  await component.getByRole("button", { name: "Preview selected data", exact: true }).click();
  const importButton = component.getByRole("button", { name: "Import selected (1)", exact: true });
  await expect(importButton).toBeEnabled();
  await expect(component.getByRole("columnheader")).toHaveText("customers_order_id");
  const switchView = component.getByRole("button", { name: "Switch workspace view" });
  await switchView.click();
  await switchView.click();
  await connect();
  await expect(component.getByLabel("Join type", { exact: true })).toHaveValue("left");
  await expect(component.getByLabel("Base column", { exact: true })).toHaveValue("order_id");
  await expect(component.getByLabel("Joined column", { exact: true })).toHaveValue("order_id");
  await expect(importButton).toBeDisabled();
  await component.getByRole("button", { name: "Preview selected data", exact: true }).click();
  await importButton.click();
  await expect(component.getByLabel("Imported selection")).toContainText(
    '"joinPlan":{"version":1,"joins":[{"source":{"catalog":"sales","schema":"reporting","name":"customers","objectType":"table"},"kind":"left","keys":[{"base":"order_id","joined":"order_id"}]',
  );
});

test("reopens a serialized JOIN whose empty filters were omitted", async ({ mount }) => {
  const restored = JSON.parse(JSON.stringify({
    ...saved,
    refresh: false,
    link: {
      ...saved.link,
      definition: { ...saved.link.definition, database: "sales" },
      object: {
        catalog: "sales", schema: "public", name: "orders", objectType: "table",
        selection: {
          columns: ["order_id"], filters: [],
          joinPlan: {
            version: 1,
            joins: [{
              source: { catalog: "sales", schema: "reporting", name: "customers", objectType: "table" },
              kind: "left", keys: [{ base: "order_id", joined: "order_id" }],
              columns: [{ column: "order_id", output: "customer_order_id" }],
            }],
          },
        },
      },
    },
  }));
  const component = await mount(<DataLinkHarness saved={restored} />);
  await component.getByLabel("Password", { exact: true }).fill("temporary-secret");
  await component.getByRole("button", { name: "Connect", exact: true }).click();
  await expect(component.getByLabel("Join type", { exact: true })).toHaveValue("left");
  await component.getByRole("button", { name: "Preview selected data", exact: true }).click();
  await expect(component.getByRole("columnheader", { name: "customer_order_id" })).toBeVisible();
});
