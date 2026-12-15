import { expect, test } from "@playwright/experimental-ct-react";
import { ProcessScreeningHarness } from "./ProcessScreeningHarness";

test("screening method notes follow results without hiding unavailable characteristics", async ({ mount }) => {
  const component = await mount(<ProcessScreeningHarness />);
  const methods = component.getByRole("button", { name: "Method and assumptions", exact: true });
  await expect(methods).toHaveAttribute("aria-expanded", "false");
  await expect(component.locator("[data-screening-report] > section").last().getByRole("button").first()).toHaveText(/Method and assumptions/);
  await expect(component.getByRole("table").getByRole("row").last()).toContainText("Missing / non-finite data; not ranked");
  await methods.click();
  await expect(component.locator("[data-analysis-block='methods'] .analysis-ui-frame-body")).not.toBeEmpty();
});

test("screening selects multiple numeric measurements and a distinct order", async ({ mount }) => {
  const component = await mount(<ProcessScreeningHarness mode="dialog" />);
  await expect(component.getByRole("checkbox", { name: "Length", exact: true })).toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Width", exact: true })).toBeChecked();
  await expect(component.getByRole("checkbox", { name: "Label", exact: true })).toHaveCount(0);
  await component.getByRole("combobox").selectOption("Order");
  await expect(component.getByRole("checkbox", { name: "Order", exact: true })).toBeDisabled();
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  const definition = JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(definition.responses.map((f: { name: string }) => f.name)).toEqual(["Length", "Width"]);
  expect(definition.order).toEqual({ name: "Order", type: "continuous" });
});

test("empty selection cannot submit and errors preserve authored inputs", async ({ mount }) => {
  const component = await mount(<ProcessScreeningHarness mode="dialog" fail />);
  await component.getByRole("checkbox", { name: "Length", exact: true }).uncheck();
  await component.getByRole("checkbox", { name: "Width", exact: true }).uncheck();
  await expect(component.getByRole("button", { name: "Apply", exact: true })).toBeDisabled();
  await expect(component.getByRole("alert")).toContainText("Select 1");
  await component.getByRole("checkbox", { name: "Length", exact: true }).check();
  await component.getByRole("combobox").selectOption("Order");
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(component.getByRole("alert")).toContainText("Cannot save this project");
  await expect(component.getByRole("combobox")).toHaveValue("Order");
  await expect(component.getByRole("checkbox", { name: "Length", exact: true })).toBeChecked();
});

test("keyboard focus traps, Escape restores opener, busy execution cannot close", async ({ mount, page }) => {
  const component = await mount(<ProcessScreeningHarness mode="dialog" pending />);
  await expect(component.getByRole("textbox")).toBeFocused();
  await page.keyboard.press("Escape");
  await component.getByRole("button", { name: "Open screening", exact: true }).click();
  await page.keyboard.press("Shift+Tab");
  await expect(component.getByRole("button", { name: "Apply", exact: true })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(component.getByRole("textbox")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(component.getByRole("button", { name: "Open screening", exact: true })).toBeFocused();
  await component.getByRole("button", { name: "Open screening", exact: true }).click();
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(component.getByRole("checkbox", { name: "Length", exact: true })).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(component.getByRole("dialog")).toBeVisible();
});

for (const width of [1100, 460]) test(`ranked and unranked evidence fits ${width}px`, async ({ mount, page }, testInfo) => {
  await page.setViewportSize({ width, height: 900 });
  const component = await mount(<ProcessScreeningHarness dark={width === 460} />);
  await expect(component.locator("[data-screening-report]")).toBeVisible();
  const table = component.getByRole("table", { name: "Ranked characteristics and unavailable results" });
  await expect(table.getByRole("rowheader")).toHaveText(["Length", "Width"]);
  await expect(table.getByRole("row").last()).toContainText("Missing / non-finite data; not ranked");
  await expect(component.getByText("20 source rows; 1 of 2 characteristics assessable.", { exact: true })).toBeVisible();
  await expect(component.locator("canvas")).toHaveCount(1);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await page.screenshot({ path: testInfo.outputPath(`screening-${width}.png`), fullPage: true });
});

for (const state of ["pending", "error", "unavailable"] as const) test(`${state} results do not paint ranked chart data`, async ({ mount }) => {
  const component = await mount(<ProcessScreeningHarness pending={state === "pending"} fail={state === "error"} unavailable={state === "unavailable"} />);
  if (state === "pending") await expect(component.getByRole("status")).toContainText("Calculating Process Screening");
  if (state === "error") await expect(component.getByRole("alert")).toContainText("Resolve missing observation-order");
  if (state === "unavailable") await expect(component.getByRole("alert")).toContainText("No characteristic can be ranked");
  await expect(component.locator("canvas")).toHaveCount(0);
});

test("localized narrow dark dialog fits without page overflow", async ({ mount, page }) => {
  await page.setViewportSize({ width: 460, height: 900 });
  const component = await mount(<ProcessScreeningHarness mode="dialog" locale="zh-CN" dark />);
  await expect(component.getByRole("dialog", { name: "过程筛选", exact: true })).toBeVisible();
  await expect(component.getByRole("checkbox", { name: "Length", exact: true })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});
