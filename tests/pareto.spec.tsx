import { expect, test } from "@playwright/experimental-ct-react";
import { ParetoHarness } from "./ParetoHarness";

test("Pareto method notes follow the visible ranked evidence", async ({ mount }) => {
  const component = await mount(<ParetoHarness />);
  const methods = component.getByRole("button", { name: "Method and assumptions", exact: true });
  await expect(methods).toHaveAttribute("aria-expanded", "false");
  await expect(component.locator("[data-pareto-report] > section").last().getByRole("button").first()).toHaveText(/Method and assumptions/);
  await expect(component.getByRole("table")).toBeVisible();
  await methods.click();
  await expect(component.locator("[data-analysis-block='methods'] .analysis-ui-frame-body")).not.toBeEmpty();
});

test("Pareto accepts raw rows and optional distinct frequency input", async ({ mount }) => {
  const component = await mount(<ParetoHarness mode="dialog" />);
  await expect(component.getByRole("combobox", { name: "Defect category", exact: true })).toHaveValue("Defect");
  await expect(component.getByRole("combobox", { name: "Frequency column (optional)", exact: true })).toHaveValue("");
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  const raw = JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(raw.frequency).toBeNull();
  await component.getByRole("button", { name: "Open Pareto", exact: true }).click();
  await component.getByRole("combobox", { name: "Frequency column (optional)", exact: true }).selectOption("Count");
  await component.getByRole("combobox", { name: "Defect category", exact: true }).selectOption("Count");
  await expect(component.getByRole("combobox", { name: "Frequency column (optional)", exact: true })).toHaveValue("");
  await component.getByRole("combobox", { name: "Defect category", exact: true }).selectOption("Defect");
  await component.getByRole("combobox", { name: "Frequency column (optional)", exact: true }).selectOption("Count");
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  const weighted = JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(weighted.category).toEqual({ name: "Defect", type: "nominal" });
  expect(weighted.frequency).toEqual({ name: "Count", type: "continuous" });
});

test("keyboard focus remains trapped; Escape cancels and restores opener focus", async ({ mount, page }) => {
  const component = await mount(<ParetoHarness mode="dialog" />);
  await expect(component.getByRole("textbox")).toBeFocused();
  await page.keyboard.press("Escape");
  await component.getByRole("button", { name: "Open Pareto", exact: true }).click();
  await expect(component.getByRole("textbox")).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(component.getByRole("button", { name: "Apply", exact: true })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(component.getByRole("textbox")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(component.getByRole("dialog")).toHaveCount(0);
  await expect(component.getByRole("button", { name: "Open Pareto", exact: true })).toBeFocused();
});

test("recoverable save errors stay inline and retain selected frequency", async ({ mount }) => {
  const component = await mount(<ParetoHarness mode="dialog" fail />);
  await component.getByRole("combobox", { name: "Frequency column (optional)", exact: true }).selectOption("Count");
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(component.getByRole("alert")).toContainText("Cannot save this project");
  await expect(component.getByRole("combobox", { name: "Frequency column (optional)", exact: true })).toHaveValue("Count");
  await expect(component.getByRole("button", { name: "Apply", exact: true })).toBeEnabled();
});

test("pending submission disables inputs, prevents repeat Apply and does not Escape-close", async ({ mount, page }) => {
  const component = await mount(<ParetoHarness mode="dialog" pending />);
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(component.getByRole("button", { name: "Calculating Pareto analysis...", exact: true })).toBeDisabled();
  await expect(component.getByRole("combobox", { name: "Defect category", exact: true })).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(component.getByRole("dialog")).toBeVisible();
});

for (const width of [1100, 460]) test(`Pareto chart and ranked counts paint within ${width}px`, async ({ mount, page }, testInfo) => {
  await page.setViewportSize({ width, height: 900 });
  const component = await mount(<ParetoHarness dark={width === 460} />);
  await expect(component.locator("[data-pareto-report]")).toBeVisible();
  await expect(component.getByText("The leading 3 categories account for 90% of occurrences.", { exact: true })).toBeVisible();
  await expect(component.getByRole("table", { name: "Ranked categories" }).getByRole("rowheader")).toHaveText(["Scratch", "Dent", "Burr", "Stain", "None"]);
  const canvas = component.locator("canvas");
  await expect(canvas).toHaveCount(1);
  expect(await canvas.evaluate((node) => {
    const element = node as HTMLCanvasElement;
    return element.getContext("2d")?.getImageData(0, 0, element.width, element.height).data.some((n, i) => i % 4 === 3 && n > 0);
  })).toBe(true);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await page.screenshot({ path: testInfo.outputPath(`pareto-${width}.png`), fullPage: true });
});

test("large rankings page all categories without changing full-total percentages", async ({ mount }) => {
  const component = await mount(<ParetoHarness many />);
  const table = component.getByRole("table", { name: "Ranked categories" });
  await expect(table.getByRole("rowheader")).toHaveCount(50);
  await expect(table.getByRole("rowheader").first()).toHaveText("Category 1");
  await component.getByRole("button", { name: "Next categories", exact: true }).click();
  await expect(table.getByRole("rowheader").first()).toHaveText("Category 51");
  await expect(table.getByRole("rowheader").last()).toHaveText("Category 100");
  await expect(component.getByRole("button", { name: "Next categories", exact: true })).toBeDisabled();
  await component.getByRole("button", { name: "Previous categories", exact: true }).click();
  await expect(table.getByRole("rowheader").first()).toHaveText("Category 1");
});

test("live report embed resolves a saved Pareto analysis", async ({ mount, page }) => {
  const component = await mount(<ParetoHarness mode="report" />);
  await expect(page.locator('[data-kind="pareto"]')).toBeVisible();
  await expect(component.locator("[data-pareto-report]")).toBeVisible();
  await expect(component.getByRole("table", { name: "Ranked categories" })).toBeVisible();
  await expect(component.locator("canvas")).toHaveCount(1);
  await expect(component.getByRole("main")).toHaveCount(0);
});

for (const mode of ["pending", "error"] as const) test(`Pareto ${mode} state has no stale output`, async ({ mount }) => {
  const component = await mount(<ParetoHarness pending={mode === "pending"} fail={mode === "error"} />);
  if (mode === "pending") await expect(component.getByRole("status")).toContainText("Calculating Pareto analysis...");
  else await expect(component.getByRole("alert")).toContainText("Resolve missing frequency values");
  await expect(component.locator("[data-pareto-report]")).toHaveCount(0);
  await expect(component.locator("canvas")).toHaveCount(0);
});

test("localized narrow dark dialog fits without page overflow", async ({ mount, page }) => {
  await page.setViewportSize({ width: 460, height: 900 });
  const component = await mount(<ParetoHarness mode="dialog" locale="zh-CN" dark />);
  await expect(component.getByRole("dialog", { name: "帕累托分析", exact: true })).toBeVisible();
  await expect(component.getByRole("combobox", { name: "缺陷类别", exact: true })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});
