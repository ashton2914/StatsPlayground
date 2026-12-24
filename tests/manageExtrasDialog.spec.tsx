import { expect, test } from "@playwright/experimental-ct-react";

import { ManageExtrasDialogHarness } from "./ManageExtrasDialogHarness";

test("uses prop-driven initial selections once, then preserves user changes across rerenders", async ({ mount }) => {
  const component = await mount(
    <ManageExtrasDialogHarness
      initialSelectedColIndices={[-1, 1, 9, 1.5]}
      initialExtraKinds={["spec", "valueOrder", "bogus" as unknown as never]}
    />,
  );

  await expect(component.getByRole("checkbox", { name: "Column A" })).not.toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Column B" })).toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Column C" })).not.toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Spec" })).toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Unit" })).not.toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Range Check" })).not.toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Notes" })).not.toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Value Order" })).toHaveCount(0);

  await component.getByText("Column A").click();
  await component.getByRole("button", { name: "Rerender shell" }).click();

  await expect(component.getByRole("checkbox", { name: "Column A" })).toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Column B" })).toBeChecked();

  await component.getByRole("button", { name: "Remount dialog" }).click();

  await expect(component.getByRole("checkbox", { name: "Column A" })).not.toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Column B" })).toBeChecked();
});

test("keeps current defaults when initial selection props are absent", async ({ mount }) => {
  const component = await mount(<ManageExtrasDialogHarness />);

  await expect(component.getByRole("checkbox", { name: "Column A" })).toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Column B" })).toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Column C" })).toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Unit" })).toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Spec" })).toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Range Check" })).not.toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Notes" })).not.toBeChecked();
});

test("exports staged properties when the WebView does not provide a JavaScript prompt", async ({ mount, page }) => {
  const createRequests: unknown[] = [];
  await page.exposeFunction("recordPropertyTableCreation", (request: unknown) => {
    createRequests.push(request);
  });
  await page.evaluate(() => {
    window.prompt = () => null;
    Object.defineProperty(window, "__TAURI_INTERNALS__", {
      configurable: true,
      value: {
        invoke: async (command: string, args: { request: { name: string } }) => {
          if (command === "create_table_from_rows") {
            await (window as unknown as {
              recordPropertyTableCreation: (request: unknown) => Promise<void>;
            }).recordPropertyTableCreation(args.request);
            return { id: "properties", name: args.request.name };
          }
          if (command === "list_datasets") {
            return [{ id: "properties", name: "Inspection limits" }];
          }
          throw new Error(`Unexpected command: ${command}`);
        },
      },
    });
  });

  const component = await mount(
    <ManageExtrasDialogHarness initialSelectedColIndices={[1, 2]} initialExtraKinds={["spec"]} />,
  );
  await component.getByRole("button", { name: "Next" }).click();
  const blankColumnLower = component.getByRole("row", { name: /Column B/ }).getByRole("spinbutton").first();
  await blankColumnLower.fill("0.25");
  const openExport = component.getByRole("button", { name: "Export to property table" });
  const exportName = component.getByRole("textbox", { name: "Table name" });

  await openExport.click();
  await expect(exportName).toHaveValue("ExtraProperties", { timeout: 3000 });
  await expect(exportName).toBeFocused();
  await exportName.press("Escape");
  await expect(exportName).toHaveCount(0);
  await expect(openExport).toBeFocused();
  await expect(blankColumnLower).toHaveValue("0.25");
  expect(createRequests).toHaveLength(0);

  await openExport.click();
  await exportName.fill("bad/name");
  await exportName.press("Enter");
  await expect(component.getByRole("alert")).toContainText("invalid characters");
  await expect(exportName).toHaveValue("bad/name");
  expect(createRequests).toHaveLength(0);

  await exportName.fill("Inspection limits");
  await exportName.press("Enter");
  await expect(component.getByRole("status")).toContainText('Exported to "Inspection limits" (2 rows)');
  await expect(component.getByRole("combobox").getByRole("option", { name: "Inspection limits" })).toHaveCount(1);
  expect(createRequests).toEqual([{
    name: "Inspection limits",
    columnNames: ["Column name", "Spec / Lower", "Spec / Target", "Spec / Upper"],
    columnTypes: ["VARCHAR", "DOUBLE", "DOUBLE", "DOUBLE"],
    rows: [["Column B", 0.25, null, null], ["Column C", 1, 2, 3]],
  }]);
});

test("direct checkbox and label clicks keep selection counts and batch rows synchronized", async ({ mount }) => {
  const component = await mount(<ManageExtrasDialogHarness />);
  const columnB = component.getByRole("checkbox", { name: "Column B" });

  await columnB.click();
  await expect(columnB).not.toBeChecked();
  await expect(component.getByText("Columns (2/3)", { exact: false })).toBeVisible();

  await columnB.click();
  await expect(columnB).toBeChecked();
  await expect(component.getByText("Columns (3/3)", { exact: false })).toBeVisible();

  await component.getByText("Column C", { exact: true }).click();
  await expect(component.getByRole("checkbox", { name: "Column C" })).not.toBeChecked();
  await expect(component.getByText("Columns (2/3)", { exact: false })).toBeVisible();
  await component.getByRole("button", { name: "Next", exact: true }).click();
  await expect(component.getByRole("cell", { name: "Column A", exact: true })).toBeVisible();
  await expect(component.getByRole("cell", { name: "Column B", exact: true })).toBeVisible();
  await expect(component.getByRole("cell", { name: "Column C", exact: true })).toHaveCount(0);
  await component.getByRole("button", { name: /Back$/ }).click();
  await expect(component.getByRole("checkbox", { name: "Column C" })).not.toBeChecked();
});

test("checkbox range and Ctrl toggles agree with empty selection and Next eligibility", async ({ mount }) => {
  const component = await mount(<ManageExtrasDialogHarness />);
  const columnA = component.getByRole("checkbox", { name: "Column A" });
  const columnB = component.getByRole("checkbox", { name: "Column B" });
  const columnC = component.getByRole("checkbox", { name: "Column C" });

  await columnA.click();
  await columnC.click({ modifiers: ["Shift"] });
  await expect(columnA).not.toBeChecked();
  await expect(columnB).not.toBeChecked();
  await expect(columnC).not.toBeChecked();
  await expect(component.getByText("Columns (0/3)", { exact: false })).toBeVisible();
  await expect(component.getByRole("button", { name: "Next", exact: true })).toBeDisabled();

  await columnB.click({ modifiers: ["Control"] });
  await expect(columnB).toBeChecked();
  await expect(component.getByText("Columns (1/3)", { exact: false })).toBeVisible();
  await expect(component.getByRole("button", { name: "Next", exact: true })).toBeEnabled();

  await component.getByRole("button", { name: "Select All", exact: true }).click();
  await expect(columnA).toBeChecked();
  await expect(columnB).toBeChecked();
  await expect(columnC).toBeChecked();
  await component.getByRole("button", { name: "Select None", exact: true }).click();
  await expect(columnA).not.toBeChecked();
  await expect(columnB).not.toBeChecked();
  await expect(columnC).not.toBeChecked();
  await expect(component.getByRole("button", { name: "Next", exact: true })).toBeDisabled();
});

test("typing decimal specification limits preserves their numeric meaning", async ({ mount }) => {
  const component = await mount(
    <ManageExtrasDialogHarness initialSelectedColIndices={[0]} initialExtraKinds={["spec"]} />,
  );
  await component.getByRole("button", { name: "Next", exact: true }).click();
  const limits = component.getByRole("spinbutton");

  await limits.nth(1).pressSequentially("10.00");
  await expect(limits.nth(1)).toHaveJSProperty("valueAsNumber", 10);
  await limits.nth(0).pressSequentially("9.90");
  await expect(limits.nth(0)).toHaveJSProperty("valueAsNumber", 9.9);
  await limits.nth(2).pressSequentially("10.10");
  await expect(limits.nth(2)).toHaveJSProperty("valueAsNumber", 10.1);
  await component.getByRole("button", { name: "Rerender shell" }).click();
  await expect(limits.nth(1)).toHaveValue("10.00");
  await component.getByRole("button", { name: "Apply to columns", exact: true }).click();
  await expect.poll(async () => JSON.parse(await component.getByTestId("saved-extras").innerText())).toEqual([
    { unit: { value: "mm" }, spec: { lsl: 9.9, target: 10, usl: 10.1 } },
    null,
    { spec: { lsl: 1, target: 2, usl: 3 } },
  ]);

  await component.getByRole("button", { name: "Remount dialog" }).click();
  await component.getByRole("button", { name: "Next", exact: true }).click();
  await expect(limits.nth(1)).toHaveJSProperty("valueAsNumber", 10);
  await limits.nth(0).fill("8.5");
  await component.getByRole("button", { name: "Reload", exact: true }).click();
  await expect(limits.nth(0)).toHaveJSProperty("valueAsNumber", 9.9);
  await limits.nth(1).fill("");
  await component.getByRole("button", { name: "Apply to columns", exact: true }).click();
  await expect.poll(async () => JSON.parse(await component.getByTestId("saved-extras").innerText())).toEqual([
    { unit: { value: "mm" }, spec: { lsl: 9.9, target: null, usl: 10.1 } },
    null,
    { spec: { lsl: 1, target: 2, usl: 3 } },
  ]);
});

test("typing negative decimal and zero specs saves numbers without altering other extras", async ({ mount }) => {
  const component = await mount(
    <ManageExtrasDialogHarness initialSelectedColIndices={[0]} initialExtraKinds={["spec"]} />,
  );
  await component.getByRole("button", { name: "Next", exact: true }).click();
  const limits = component.getByRole("spinbutton");
  await limits.nth(0).pressSequentially("-0.50");
  await limits.nth(1).pressSequentially("0.00");
  await limits.nth(2).pressSequentially("0.50");
  await component.getByRole("button", { name: "Apply to columns", exact: true }).click();
  await expect.poll(async () => JSON.parse(await component.getByTestId("saved-extras").innerText())).toEqual([
    { unit: { value: "mm" }, spec: { lsl: -0.5, target: 0, usl: 0.5 } },
    null,
    { spec: { lsl: 1, target: 2, usl: 3 } },
  ]);
});
