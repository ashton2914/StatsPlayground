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
