import { expect, test } from "@playwright/experimental-ct-react";
import { ProcessCapabilityHarness } from "./ProcessCapabilityHarness";
import { AnalysisViewHarness } from "./AnalysisViewHarness";

test("capability method notes do not hide specification validation or submit the dialog", async ({ mount }) => {
  const component = await mount(<ProcessCapabilityHarness specs={{}} />);
  const methods = component.getByRole("button", { name: "Method and assumptions", exact: true });
  await expect(methods).toHaveAttribute("aria-expanded", "false");
  await expect(component.getByRole("dialog").getByRole("status")).toContainText("Set at least one finite limit");
  await methods.focus();
  await methods.press("Enter");
  await expect(methods).toHaveAttribute("aria-expanded", "true");
  await expect(component.getByLabel("Submitted study")).toBeEmpty();
  await expect(component.getByRole("button", { name: "Apply", exact: true })).toBeDisabled();
});

test("numeric group labels can be selected, submitted and reopened without changing column types", async ({ mount }) => {
  const component = await mount(<ProcessCapabilityHarness />);
  const by = component.getByRole("combobox", { name: "By group (optional)", exact: true });
  const subgroup = component.getByRole("combobox", { name: "Nested subgroup (optional)", exact: true });
  await expect(subgroup.locator('option[value="Subgroup"]')).toHaveCount(1);
  await expect(by.locator('option[value="Numeric batch"]')).toHaveCount(1);
  await expect(subgroup.locator('option[value="Measurement"]')).toBeDisabled();
  await by.selectOption("Numeric batch");
  await expect(subgroup.locator('option[value="Numeric batch"]')).toBeDisabled();
  await subgroup.selectOption("Subgroup");
  await expect(by.locator('option[value="Subgroup"]')).toBeDisabled();
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  const item = JSON.parse(await component.getByLabel("Submitted study").innerText());
  expect(item.by).toEqual([{ name: "Numeric batch", type: "continuous" }]);
  expect(item.nestedSubgroup).toEqual({ name: "Subgroup", type: "continuous" });
  await component.unmount();
  const reopened = await mount(<ProcessCapabilityHarness initialItem={item} />);
  await expect(reopened.getByRole("combobox", { name: "By group (optional)", exact: true })).toHaveValue("Numeric batch");
  await expect(reopened.getByRole("combobox", { name: "Nested subgroup (optional)", exact: true })).toHaveValue("Subgroup");
  await expect(reopened.getByRole("button", { name: "Apply", exact: true })).toBeEnabled();
});

test("focused inputs submit one response and supported roles without a specification override", async ({ mount }) => {
  const component = await mount(<ProcessCapabilityHarness />);
  await expect(component.getByRole("combobox")).toHaveCount(3);
  await component.getByRole("combobox", { name: "By group (optional)", exact: true }).selectOption("Group");
  await component.getByRole("combobox", { name: "Nested subgroup (optional)", exact: true }).selectOption("Batch");
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  const item = JSON.parse(await component.getByLabel("Submitted study").innerText());
  expect(item.responses.map((r: { name: string }) => r.name)).toEqual(["Measurement"]);
  expect(item.by[0].name).toBe("Group");
  expect(item.nestedSubgroup.name).toBe("Batch");
  expect(item.weight).toBeNull();
  expect(item.frequency).toBeNull();
  expect(item.analysis).toEqual({ confidenceLevel: 0.95, specLimits: {}, fitAll: false, fitDistributions: ["normal"] });
});

for (const [label, specs] of Object.entries({ missing: {}, reversed: { lsl: 12, usl: 8 }, targetOutside: { usl: 12, target: 13 } })) {
  test(`invalid ${label} specifications block Apply inline`, async ({ mount }) => {
    const component = await mount(<ProcessCapabilityHarness specs={specs} />);
    await expect(component.getByRole("dialog").getByRole("status")).toContainText("Set at least one finite limit");
    await expect(component.getByRole("button", { name: "Apply", exact: true })).toBeDisabled();
    await expect(component.getByRole("alertdialog")).toHaveCount(0);
    await component.getByRole("combobox", { name: "Measurement", exact: true }).selectOption("Other");
    await expect(component.getByRole("button", { name: "Apply", exact: true })).toBeEnabled();
  });
}

test("specification management retains inputs and reads refreshed one-sided column limits", async ({ mount }) => {
  const component = await mount(<ProcessCapabilityHarness specs={{}} />);
  await component.getByRole("textbox").fill("Retained draft");
  await component.getByRole("combobox", { name: "Nested subgroup (optional)", exact: true }).selectOption("Batch");
  await component.getByRole("button", { name: "Manage column specifications", exact: true }).click();
  await component.getByRole("button", { name: "Save column limits and resume" }).click();
  await expect(component.getByRole("textbox")).toHaveValue("Retained draft");
  await expect(component.getByRole("combobox", { name: "Nested subgroup (optional)", exact: true })).toHaveValue("Batch");
  await expect(component.locator("dd").last()).toHaveText("15");
  await expect(component.getByRole("button", { name: "Apply", exact: true })).toBeEnabled();
});

test("save errors and invalid confidence stay inline without discarding inputs", async ({ mount }) => {
  const component = await mount(<ProcessCapabilityHarness fail />);
  const confidence = component.getByRole("spinbutton");
  await confidence.fill("1");
  await expect(component.getByRole("button", { name: "Apply", exact: true })).toBeDisabled();
  await confidence.fill("0.99");
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(component.getByRole("alert")).toContainText("Cannot save this project");
  await expect(confidence).toHaveValue("0.99");
  await expect(component.getByRole("button", { name: "Apply", exact: true })).toBeEnabled();
});

test("keyboard focus is trapped and Escape cancels", async ({ mount, page }) => {
  const component = await mount(<ProcessCapabilityHarness />);
  await expect(component.getByRole("textbox")).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(component.getByRole("button", { name: "Apply", exact: true })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(component.getByRole("textbox")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(component.getByRole("dialog")).toHaveCount(0);
  await expect(component.getByLabel("Submitted study")).toHaveText("cancelled");
});

test("localized narrow dark inputs remain within the viewport", async ({ mount, page }) => {
  await page.setViewportSize({ width: 460, height: 900 });
  const component = await mount(<ProcessCapabilityHarness locale="zh-CN" dark />);
  await expect(component.getByRole("dialog", { name: "过程能力", exact: true })).toBeVisible();
  await expect(component.getByRole("button", { name: "管理列规格限", exact: true })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});

test("focused report preserves By groups and backend capability graphs but hides generic Distribution sections", async ({ mount }) => {
  const component = await mount(<AnalysisViewHarness capabilityOnly mode="multiResponseBy" />);
  await expect(component.locator('[data-graph-role="processCapability"]')).toHaveCount(12);
  await expect(component.locator('[data-graph-role="distributionComposite"]')).toHaveCount(0);
  await expect(component.locator('[data-analysis-surface="overall"],[data-analysis-surface="continuousFit"]')).toHaveCount(0);
  await expect(component.getByRole("rowheader", { name: "cpk", exact: true }).first()).toBeVisible();
  await expect(component.getByTestId(/graph-signatures:/).first()).toContainText("histogram");
});

for (const mode of ["default", "loading", "error"] as const) test(`focused ${mode} surface does not show unrelated graphs`, async ({ mount }) => {
  const component = await mount(<AnalysisViewHarness capabilityOnly mode={mode} />);
  await expect(component.getByText(mode === "default" ? /Capability unavailable/ : mode === "loading" ? "Loading report..." : "distribution failed", { exact: mode !== "default" })).toBeVisible();
  await expect(component.locator('[data-graph-role="distributionComposite"]')).toHaveCount(0);
});
