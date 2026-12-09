import { expect, test } from "@playwright/experimental-ct-react";

import { DataLinkHarness } from "./DataLinkHarness";

test("previews and imports the same PostgreSQL selection", async ({ mount }) => {
  const component = await mount(<DataLinkHarness />);
  await expect(component.getByText("PostgreSQL", { exact: true })).toBeVisible();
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

test("modified DataLink requires a deliberate choice and cancel leaves the table alone", async ({ mount }) => {
  const component = await mount(<DataLinkHarness saved={saved} />);
  await expect(component.getByRole("alert")).toContainText("This table has changed");
  await expect(component.getByRole("button", { name: "Replace current table" })).toBeDisabled();
  await component.getByRole("button", { name: "Cancel" }).click();
  await expect(component.getByLabel("Import request")).toBeEmpty();
});

test("reimport to a new table preserves the modified table", async ({ mount }) => {
  const component = await mount(<DataLinkHarness saved={saved} downstreamProblems={[]} />);
  await component.getByLabel("Password").fill("temporary-secret");
  await component.getByRole("button", { name: "Import into a new table" }).click();
  await expect(component.getByLabel("Downstream table")).toBeEmpty();
  await expect(component.getByLabel("Import request")).toHaveText('{"target":"Local data_2","options":{"linkName":"Local data_2"}}');
});

test("confirmed reimport carries the observed table and DataLink revisions", async ({ mount }) => {
  const component = await mount(<DataLinkHarness saved={saved} />);
  await component.getByLabel("Password").fill("temporary-secret");
  await component.getByRole("button", { name: "Replace current table" }).click();
  await expect(component.getByLabel("Import request")).toHaveText(
    '{"target":"Local data","options":{"linkName":"Source A","refresh":{"tableId":"table-a","expectedRevision":2,"expectedGeneration":4,"replaceModified":true}}}',
  );
});

test("refresh reports downstream problems after replacing the source without offering a second replacement", async ({ mount }) => {
  const component = await mount(<DataLinkHarness saved={saved} downstreamProblems={["Stack: output was edited"]} />);
  await component.getByLabel("Password").fill("temporary-secret");
  await component.getByRole("button", { name: "Replace current table" }).click();
  await expect(component.getByLabel("Downstream table")).toHaveText("table-a");
  await expect(component.getByText("Stack: output was edited")).toBeVisible();
  await expect(component.getByText("The table was updated. Some downstream work did not complete.")).toBeVisible();
  await expect(component.getByRole("button", { name: "Replace current table" })).toHaveCount(0);
  await expect(component.getByRole("button", { name: "Close" })).toBeEnabled();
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
  await expect(settings.getByLabel("TLS mode")).toHaveValue("disabled");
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
