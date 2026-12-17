import { expect, test } from "@playwright/experimental-ct-react";
import { OcCurveHarness } from "./OcCurveHarness";

test("OC method notes follow results and keep model assumptions available on demand", async ({ mount }) => {
  const view = await mount(<OcCurveHarness />);
  const methods = view.getByRole("button", { name: "Method and assumptions", exact: true });
  await expect(methods).toHaveAttribute("aria-expanded", "false");
  await expect(view.locator("[data-oc-curve-report] > section").last().getByRole("button").first()).toHaveText(/Method and assumptions/);
  await expect(view.getByText(/independent Bernoulli/)).toHaveCount(0);
  await expect(view.getByRole("table").first()).toBeVisible();
  await methods.click();
  await expect(view.getByText(/independent Bernoulli/)).toBeVisible();
});

test("OC creates from an empty worksheet without selecting columns", async ({ mount }) => {
  const view = await mount(<OcCurveHarness mode="dialog" />);
  await expect(view.getByRole("dialog", { name: "OC Curves", exact: true })).toBeVisible();
  await expect(view.getByText(/no worksheet observations or columns/)).toBeVisible();
  await expect(view.getByText(/independent Bernoulli/)).toBeVisible();
  await expect(view.getByLabel("Sample size (n)", { exact: true })).toHaveValue("50");
  await view.getByRole("button", { name: "Apply", exact: true }).click();
  const definition = JSON.parse(await view.getByLabel("Submitted definition").innerText());
  expect(definition.model).toEqual({ type: "binomial" });
  expect(definition.plans[0]).toMatchObject({ sampleSize: 50, acceptanceNumber: 1 });
  expect(definition.evaluationPoints).toEqual([]);
  expect(definition.riskPoints).toBeNull();
});

test("finite lot uses exact counts, explicit assumptions and an eight-percent sample", async ({ mount }) => {
  const view = await mount(<OcCurveHarness mode="dialog" />);
  await view.getByRole("combobox", { name: "Statistical model", exact: true }).selectOption("hypergeometric");
  await expect(view.getByText(/without replacement/)).toBeVisible();
  await view.getByLabel("Sample size (n)", { exact: true }).fill("80");
  await expect(view.getByText("Sampling fraction: 8% (80 / 1,000)", { exact: true })).toBeVisible();
  await view.getByRole("button", { name: "Add quality level", exact: true }).click();
  await view.getByLabel("Nonconforming units in lot 1", { exact: true }).fill("10");
  await expect(view.getByText("1% nonconforming", { exact: true })).toBeVisible();
  await view.getByRole("button", { name: "Apply", exact: true }).click();
  const definition = JSON.parse(await view.getByLabel("Submitted definition").innerText());
  expect(definition.model).toEqual({ type: "hypergeometric", lotSize: 1000 });
  expect(definition.evaluationPoints).toEqual([{ kind: "lotCount", value: 10 }]);
});

test("plan IDs survive reorder and invalid drafts stay editable", async ({ mount }) => {
  const view = await mount(<OcCurveHarness mode="dialog" />);
  await view.getByRole("button", { name: "Add plan", exact: true }).click();
  await view.getByRole("button", { name: "Move A down", exact: true }).click();
  await expect(view.getByLabel("Plan name", { exact: true }).nth(0)).toHaveValue("B");
  await expect(view.getByLabel("Plan name", { exact: true }).nth(1)).toHaveValue("A");
  await view.getByLabel("Sample size (n)", { exact: true }).first().fill("1.5");
  await view.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(view.getByRole("alert")).toBeVisible();
  await expect(view.getByLabel("Sample size (n)", { exact: true }).first()).toHaveValue("1.5");
  await view.getByLabel("Sample size (n)", { exact: true }).first().fill("50");
  await view.getByRole("button", { name: "Apply", exact: true }).click();
  const definition = JSON.parse(await view.getByLabel("Submitted definition").innerText());
  expect(definition.plans.map((p: { name: string }) => p.name)).toEqual(["B", "A"]);
  expect(definition.plans[1].id).toBe("plan-1");
});

test("model changes visibly clear incompatible quality and risk inputs", async ({ mount }) => {
  const view = await mount(<OcCurveHarness mode="dialog" />);
  await view.getByRole("button", { name: "Add quality level", exact: true }).click();
  await view.getByLabel("Percent nonconforming 1", { exact: true }).fill("1");
  await view.getByRole("checkbox", { name: "Evaluate AQL / RQL (LTPD) risks", exact: true }).check();
  await view.getByRole("combobox", { name: "Statistical model", exact: true }).selectOption("hypergeometric");
  await expect(view.getByRole("status").filter({ hasText: "Quality levels and risk settings were cleared" })).toBeVisible();
  await expect(view.getByRole("checkbox", { name: "Evaluate AQL / RQL (LTPD) risks", exact: true })).not.toBeChecked();
  await expect(view.getByLabel("Nonconforming units in lot 1", { exact: true })).toHaveCount(0);
});

test("keyboard cancellation restores focus; busy and save errors are explicit", async ({ mount, page }) => {
  const view = await mount(<OcCurveHarness mode="dialog" fail />);
  await expect(view.getByRole("textbox").first()).toBeFocused();
  await view.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(view.getByRole("alert")).toContainText("Cannot save this project");
  await expect(view.getByRole("button", { name: "Apply", exact: true })).toBeEnabled();
  await page.keyboard.press("Escape");
  await expect(view.getByRole("dialog")).toHaveCount(0);
  await expect(view.getByRole("button", { name: "Open OC", exact: true })).toBeFocused();
  await view.update(<OcCurveHarness mode="dialog" pending />);
  await view.getByRole("button", { name: "Open OC", exact: true }).click();
  await view.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(view.getByRole("button", { name: "Calculating acceptance-sampling probabilities...", exact: true })).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(view.getByRole("dialog")).toBeVisible();
});

for (const width of [1100, 460]) test(`OC interpretation and chart fit at ${width}px`, async ({ mount, page }, info) => {
  await page.setViewportSize({ width, height: 900 });
  const view = await mount(<OcCurveHarness dark={width === 460} />);
  await expect(view.getByText("Engineering interpretation", { exact: true })).toBeVisible();
  await expect(view.getByRole("table", { name: "Plan comparison", exact: true })).toBeVisible();
  await expect(view.getByRole("table", { name: "Selected quality levels", exact: true })).toContainText("75%");
  await expect(view.getByText(/does not establish standards compliance/)).toBeVisible();
  await expect(view.locator("canvas")).toHaveCount(1);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await page.screenshot({ path: info.outputPath(`oc-${width}.png`), fullPage: true });
});

test("read-only OC report recomputes without editable controls", async ({ mount }) => {
  const view = await mount(<OcCurveHarness mode="report" />);
  await expect(view.getByText("Engineering interpretation", { exact: true })).toBeVisible();
  await expect(view.getByRole("table", { name: "Plan comparison", exact: true })).toBeVisible();
  await expect(view.getByRole("button", { name: /Edit|Create|Apply/ })).toHaveCount(0);
  await expect(view.getByRole("main")).toHaveCount(0);
});

test("risk details distinguish achieved probabilities from desired target outcomes", async ({ mount }) => {
  const view = await mount(<OcCurveHarness />);
  const risks = view.getByRole("table", { name: "Achieved risks and desired targets", exact: true });
  await expect(risks.getByRole("cell", { name: "25% (Met)", exact: true })).toBeVisible();
  await expect(risks.getByRole("cell", { name: "50% (Met)", exact: true })).toBeVisible();
});

test("qualified candidates and actual trade-offs precede the unchanged chart", async ({ mount, page }, info) => {
  await page.setViewportSize({ width: 1100, height: 900 });
  const view = await mount(<OcCurveHarness scenario="comparison" />);
  await expect(view.getByText(/Lowest-inspection candidates meeting every specified risk target: B, C/)).toBeVisible();
  await expect(view.getByText(/B: inspect 2 units; accept the lot with at most 0 nonconforming units/)).toBeVisible();
  await expect(view.getByText(/C: inspect 2 units; accept the lot with at most 0 nonconforming units/)).toBeVisible();
  await expect(view.getByText(/A uses n = 1 versus B.*n = 2.*50%.*25%/)).toBeVisible();
  await expect(view.getByText(/A has lower producer risk.*25%.*B.*43.75%.*higher consumer risk.*50%.*25%/)).toBeVisible();
  const beforeChart = await view.locator("[data-oc-curve-report]").evaluate((report) => {
    const chart = report.querySelector("canvas")!;
    return [...report.querySelectorAll("table")].slice(0, 2).every((table) =>
      !!(table.compareDocumentPosition(chart) & Node.DOCUMENT_POSITION_FOLLOWING));
  });
  expect(beforeChart).toBe(true);
  await page.screenshot({ path: info.outputPath("oc-qualified-desktop.png"), fullPage: true });
});

for (const [scenario, message] of [
  ["noTargets", /No desired risk targets.*not evaluated, not a pass/],
  ["noMatch", /No entered plan meets every specified risk target/],
  ["oneTarget", /Only the producer-risk target is specified/],
  ["noRisks", /Edit Inputs.*Evaluate AQL \/ RQL \(LTPD\) risks/],
] as const) test(`OC decision guidance distinguishes ${scenario}`, async ({ mount }) => {
  const view = await mount(<OcCurveHarness scenario={scenario} />);
  await expect(view.getByText(message)).toBeVisible();
  await expect(view.getByText(/Lowest-inspection candidates/)).toHaveCount(scenario === "oneTarget" ? 1 : 0);
});

test("finite risk evidence retains exact out-of-plot counts before the chart", async ({ mount, page }) => {
  await page.setViewportSize({ width: 460, height: 900 });
  const view = await mount(<OcCurveHarness scenario="finite" dark />);
  const risks = view.getByRole("table", { name: "Achieved risks and desired targets", exact: true });
  await expect(risks.getByRole("columnheader", { name: "RQL (LTPD)", exact: true })).toBeVisible();
  await expect(risks.getByRole("cell", { name: "1 / 4 (25%) (outside plot range)", exact: true })).toBeVisible();
  await expect(risks.getByRole("cell", { name: "2 / 4 (50%) (outside plot range)", exact: true })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});

test("Chinese dark decision report keeps all qualifying ties and shared methods", async ({ mount, page }, info) => {
  await page.setViewportSize({ width: 460, height: 900 });
  const view = await mount(<OcCurveHarness scenario="comparison" locale="zh-CN" dark mode="report" />);
  await expect(view.getByText(/B, C/).first()).toBeVisible();
  await expect(view.getByRole("table").first()).toContainText("RQL (LTPD)");
  await expect(view.getByRole("button", { name: /Edit|Create|Apply/ })).toHaveCount(0);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await page.screenshot({ path: info.outputPath("oc-qualified-chinese-dark.png"), fullPage: true });
});

test("risk settings retain percent units and always-accept plans explain the unreachable Re", async ({ mount }) => {
  const view = await mount(<OcCurveHarness mode="dialog" />);
  await view.getByLabel("Sample size (n)", { exact: true }).fill("1");
  await expect(view.getByText(/always accepts/i)).toBeVisible();
  await view.getByRole("checkbox", { name: "Evaluate AQL / RQL (LTPD) risks", exact: true }).check();
  await view.getByLabel("AQL percent nonconforming", { exact: true }).fill("1");
  await view.getByLabel("RQL (LTPD) percent nonconforming", { exact: true }).fill("5");
  await view.getByLabel("Desired maximum α (%)", { exact: true }).fill("5");
  await view.getByRole("button", { name: "Apply", exact: true }).click();
  const definition = JSON.parse(await view.getByLabel("Submitted definition").innerText());
  expect(definition.riskPoints).toEqual({ aql: { kind: "fraction", value: 0.01 },
    ltpd: { kind: "fraction", value: 0.05 }, alphaTarget: 0.05, betaTarget: null });
});

test("localized narrow dark OC editor stays within the viewport", async ({ mount, page }) => {
  await page.setViewportSize({ width: 460, height: 900 });
  const view = await mount(<OcCurveHarness mode="dialog" locale="zh-CN" dark />);
  await expect(view.getByRole("dialog", { name: "OC 曲线", exact: true })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});
