import { expect, test } from "@playwright/experimental-ct-react";
import { EngineeringContextHarness } from "./EngineeringContextHarness";

test("shared file context shows linked identity, source columns and explicit missing fields", async ({ mount }) => {
  const component = await mount(<EngineeringContextHarness />);
  const context = component.getByRole("button", { name: "Engineering context", exact: true });
  await expect(context).toHaveAttribute("aria-expanded", "false");
  await context.click();
  await expect(component.getByText("001-A", { exact: true })).toBeVisible();
  await expect(component.getByText("D1", { exact: true })).toBeVisible();
  await expect(component.getByRole("cell", { name: "P/N", exact: true })).toBeVisible();
  await expect(component.getByText(/source row ID: 1/)).toBeVisible();
  await expect(component.getByText(/Not provided.*Sub-part number/)).toBeVisible();
  await component.getByRole("button", { name: "Next contexts", exact: true }).click();
  await expect(component.getByText("006-A", { exact: true })).toBeVisible();
  await component.getByRole("combobox", { name: "Source table", exact: true }).selectOption("second");
  await expect(component.getByText("006-A", { exact: true })).toHaveCount(0);
  await expect(component.getByText(/No recognized engineering fields/)).toBeVisible();
});

test("shared context remains usable in a narrow localized dark workspace", async ({ mount, page }) => {
  await page.setViewportSize({ width: 460, height: 900 });
  const component = await mount(<EngineeringContextHarness locale="zh-CN" dark />);
  await component.getByRole("button", { name: "工程上下文", exact: true }).click();
  await expect(component.getByText("001-A", { exact: true })).toBeVisible();
  await component.getByRole("button", { name: "编辑上下文", exact: true }).click();
  await expect(component.getByRole("textbox", { name: "开发阶段", exact: true })).toHaveValue("EVT2");
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});

test("a failed file read stays explicit and can be retried", async ({ mount }) => {
  const component = await mount(<EngineeringContextHarness failFirst />);
  await component.getByRole("button", { name: "Engineering context", exact: true }).click();
  await expect(component.getByRole("alert")).toContainText("Source read failed");
  await expect(component.getByText("001-A", { exact: true })).toHaveCount(0);
  await component.getByRole("button", { name: "Retry", exact: true }).click();
  await expect(component.getByText("001-A", { exact: true })).toBeVisible();
  await expect(component.getByRole("alert")).toHaveCount(0);
});

test("editable context prefills file values, saves manual additions and resets without replacing source values", async ({ mount }) => {
  const component = await mount(<EngineeringContextHarness />);
  await component.getByRole("button", { name: "Engineering context", exact: true }).click();
  await component.getByRole("button", { name: "Edit context", exact: true }).click();
  await expect(component.getByRole("textbox", { name: "Part number", exact: true })).toHaveValue("001-A");
  await expect(component.getByRole("textbox", { name: "Revision number", exact: true })).toHaveValue("03");
  await expect(component.getByRole("textbox", { name: "Development stage", exact: true })).toHaveValue("EVT2");
  await component.getByRole("textbox", { name: "Part number", exact: true }).fill("Manual-001");
  await component.getByRole("textbox", { name: "Description", exact: true }).fill("Housing");
  await component.getByRole("textbox", { name: "Development stage", exact: true }).fill("DVT");
  await component.getByRole("button", { name: "Save context", exact: true }).click();
  await expect(component.getByText("Manual-001", { exact: true })).toBeVisible();
  await expect(component.getByText("DVT", { exact: true })).toBeVisible();
  await expect(component.getByText("001-A", { exact: true })).toBeVisible();
  await component.getByRole("button", { name: "Next contexts", exact: true }).click();
  await expect(component.getByText("Manual-001", { exact: true })).toHaveCount(0);
  await component.getByRole("button", { name: "Previous contexts", exact: true }).click();
  await expect(component.getByText("Manual-001", { exact: true })).toBeVisible();
  await component.getByRole("button", { name: "Reset to file values", exact: true }).click();
  await expect(component.getByText("Manual-001", { exact: true })).toHaveCount(0);
  await component.getByRole("combobox", { name: "Source table", exact: true }).selectOption("second");
  await component.getByRole("button", { name: "Edit context", exact: true }).click();
  await component.getByRole("textbox", { name: "Part number", exact: true }).fill("Added-PN");
  await component.getByRole("textbox", { name: "Development stage", exact: true }).fill("PVT");
  await component.getByRole("button", { name: "Save context", exact: true }).click();
  await expect(component.getByText("Added-PN", { exact: true })).toBeVisible();
  await expect(component.getByText("PVT", { exact: true })).toBeVisible();
});

test("failed context edits retain input and report the error", async ({ mount }) => {
  const component = await mount(<EngineeringContextHarness failSave />);
  await component.getByRole("button", { name: "Engineering context", exact: true }).click();
  await component.getByRole("button", { name: "Edit context", exact: true }).click();
  await component.getByRole("textbox", { name: "Development stage", exact: true }).fill("DVT");
  await component.getByRole("button", { name: "Save context", exact: true }).click();
  await expect(component.getByRole("alert")).toContainText("Context save failed");
  await expect(component.getByRole("textbox", { name: "Development stage", exact: true })).toHaveValue("DVT");
});

test("read-only projects cannot edit context", async ({ mount }) => {
  const component = await mount(<EngineeringContextHarness readOnly />);
  await component.getByRole("button", { name: "Engineering context", exact: true }).click();
  await expect(component.getByRole("button", { name: "Edit context", exact: true })).toBeDisabled();
});
