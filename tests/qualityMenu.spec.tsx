import { expect, test } from "@playwright/experimental-ct-react";
import { QualityMenuHarness } from "./QualityMenuHarness";

test("OC curves is an enabled Quality Engineering action when worksheet context is available", async ({ mount, page }) => {
  const view = await mount(<QualityMenuHarness />);
  await page.getByRole("button", { name: "Analyze", exact: true }).click();
  await page.getByRole("menuitem", { name: "Quality Engineering", exact: true }).hover();
  await page.getByRole("menuitem", { name: "OC Curves", exact: true }).click();
  await expect(view.getByLabel("Chosen action")).toHaveText("ocCurve");
  await expect(page.getByRole("menu")).toHaveCount(0);
});

test("hover opens right-side cascades and launches the chosen chart without applying", async ({ mount, page }) => {
  await mount(<QualityMenuHarness />);
  await page.getByRole("button", { name: "Analyze", exact: true }).click();
  const quality = page.getByRole("menuitem", { name: "Quality Engineering", exact: true });
  await quality.hover();
  const charts = page.getByRole("menuitem", { name: "Control Charts", exact: true });
  await expect(charts).toBeVisible();
  await charts.hover();
  const chartMenu = page.getByRole("menu", { name: "Control Charts", exact: true });
  await expect(chartMenu.getByRole("menuitem")).toHaveCount(10);
  const rootBox = await quality.boundingBox(), chartsBox = await charts.boundingBox();
  const flyoutBox = await chartMenu.boundingBox();
  expect(chartsBox!.x).toBeGreaterThanOrEqual(rootBox!.x + rootBox!.width - 2);
  expect(flyoutBox!.x).toBeGreaterThanOrEqual(chartsBox!.x + chartsBox!.width - 2);
  await chartMenu.getByRole("menuitem", { name: /EWMA/ }).click();
  await expect(page.getByRole("combobox", { name: "Chart type", exact: true })).toHaveValue("ewma");
  await expect(page.getByRole("spinbutton", { name: "Historical target mean", exact: true })).toHaveValue("");
  await expect(page.getByRole("button", { name: "Apply", exact: true })).toBeDisabled();
  await expect(page.getByRole("menu")).toHaveCount(0);
});

test("keyboard enters, navigates and dismisses one level at a time", async ({ mount, page }) => {
  await mount(<QualityMenuHarness />);
  const analyze = page.getByRole("button", { name: "Analyze", exact: true });
  await analyze.focus();
  await page.keyboard.press("ArrowDown");
  const quality = page.getByRole("menuitem", { name: "Quality Engineering", exact: true });
  await expect(quality).toBeFocused();
  await page.keyboard.press("ArrowRight");
  const charts = page.getByRole("menuitem", { name: "Control Charts", exact: true });
  await expect(charts).toBeFocused();
  await page.keyboard.press("ArrowRight");
  const menu = page.getByRole("menu", { name: "Control Charts", exact: true });
  await expect(menu.getByRole("menuitem").first()).toBeFocused();
  await page.keyboard.press("End");
  await expect(menu.getByRole("menuitem").last()).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(menu.getByRole("menuitem").first()).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await expect(charts).toBeFocused();
  await expect(menu).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(quality).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(analyze).toBeFocused();
  await expect(page.getByRole("menu")).toHaveCount(0);
});

test("click opens submenus, other actions close the tree, and outside click dismisses", async ({ mount, page }) => {
  await mount(<QualityMenuHarness />);
  const analyze = page.getByRole("button", { name: "Analyze", exact: true });
  await analyze.click();
  await page.getByRole("menuitem", { name: "Quality Engineering", exact: true }).click();
  await page.getByRole("menuitem", { name: "Pareto Analysis", exact: true }).click();
  await expect(page.getByLabel("Chosen action")).toHaveText("pareto");
  await expect(page.getByRole("menu")).toHaveCount(0);
  await analyze.click();
  await page.getByRole("menuitem", { name: "Quality Engineering", exact: true }).hover();
  await page.getByRole("menuitem", { name: "Control Charts", exact: true }).hover();
  await page.getByRole("button", { name: "Outside", exact: true }).click();
  await expect(page.getByRole("menu")).toHaveCount(0);
  await analyze.click();
  await page.getByRole("button", { name: "Help", exact: true }).hover();
  await expect(page.getByRole("menu", { name: "Analyze", exact: true })).toHaveCount(0);
  await page.getByRole("menuitem", { name: "About", exact: true }).click();
  await expect(page.getByLabel("Chosen action")).toHaveText("help");
});

test("missing-table/read-only guard disables actions without hiding the feature group", async ({ mount, page }) => {
  await mount(<QualityMenuHarness disabled />);
  await page.getByRole("button", { name: "Analyze", exact: true }).click();
  await page.getByRole("menuitem", { name: "Quality Engineering", exact: true }).hover();
  const menu = page.getByRole("menu", { name: "Quality Engineering", exact: true });
  for (const action of await menu.getByRole("menuitem").all()) await expect(action).toBeDisabled();
  await page.getByRole("menuitem", { name: "Control Charts", exact: true }).hover();
  await expect(page.getByRole("menu", { name: "Control Charts", exact: true })).toHaveCount(0);
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("translated dark cascades fit the right and bottom viewport edges", async ({ mount, page }) => {
  await page.setViewportSize({ width: 620, height: 420 });
  await mount(<QualityMenuHarness locale="zh-CN" dark right bottom />);
  await page.getByRole("button", { name: "Analyze", exact: true }).focus();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("menu")).toHaveCount(3);
  for (const menu of await page.getByRole("menu").all()) {
    const box = await menu.boundingBox();
    expect(box!.x).toBeGreaterThanOrEqual(0);
    expect(box!.y).toBeGreaterThanOrEqual(0);
    expect(box!.x + box!.width).toBeLessThanOrEqual(620);
    expect(box!.y + box!.height).toBeLessThanOrEqual(420);
  }
  await expect(page.getByRole("menuitem", { name: /CUSUM/ })).toBeVisible();
});

test("review regressions: mouse Escape, legacy activation and resize anchoring", async ({ mount, page }) => {
  await page.setViewportSize({ width: 1100, height: 800 });
  await mount(<QualityMenuHarness right bottom />);
  const analyze = page.getByRole("button", { name: "Analyze", exact: true });
  const quality = page.getByRole("menuitem", { name: "Quality Engineering", exact: true });
  const charts = page.getByRole("menuitem", { name: "Control Charts", exact: true });
  await analyze.click();
  await quality.hover();
  await charts.hover();
  await page.keyboard.press("Escape");
  await expect.soft(page.getByRole("menu"), "Escape must dismiss mouse-opened menus").toHaveCount(0);
  await page.getByRole("button", { name: "Outside", exact: true }).click();
  await analyze.focus();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await expect.soft(page.getByLabel("Chosen action"), "legacy div actions must activate with Enter").toHaveText("legacy");
  await page.getByRole("button", { name: "Outside", exact: true }).click();
  await page.getByRole("button", { name: "Help", exact: true }).click();
  await page.getByRole("menuitem", { name: "About", exact: true }).click();
  await analyze.focus();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("End");
  await page.keyboard.press("Space");
  await expect(page.getByLabel("Chosen action"), "legacy div actions must also activate with Space").toHaveText("legacy");
  await page.getByRole("button", { name: "Outside", exact: true }).click();
  await page.mouse.move(0, 0);
  await analyze.focus();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  for (const viewport of [{ width: 760, height: 420 }, { width: 1100, height: 800 }]) {
    await page.setViewportSize(viewport);
    await expect.poll(async () => {
      const parent = await charts.boundingBox();
      const child = await page.getByRole("menu", { name: "Control Charts", exact: true }).boundingBox();
      if (!parent || !child) return Infinity;
      return Math.min(Math.abs(child.x - (parent.x + parent.width - 1)), Math.abs(child.x + child.width - (parent.x + 1)));
    }, { message: "resized flyout must still touch its parent edge" }).toBeLessThan(2);
    await expect.poll(async () => {
      const parent = await charts.boundingBox();
      const child = await page.getByRole("menu", { name: "Control Charts", exact: true }).boundingBox();
      if (!parent || !child) return Infinity;
      const expectedTop = Math.max(8, Math.min(parent.y, viewport.height - child.height - 8));
      return Math.abs(child.y - expectedTop);
    }, { message: "resized flyout must follow its parent's vertical movement" }).toBeLessThan(2);
  }
});
