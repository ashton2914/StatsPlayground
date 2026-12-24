import { expect, test } from "@playwright/experimental-ct-react";
import { MultivariateCorrelationHarness } from "./MultivariateCorrelationHarness";

test("likely IDs are flagged, opt-in only, and retained when editing", async ({ mount }) => {
  const c = await mount(<MultivariateCorrelationHarness mode="dialog" scenario="engineering" />);
  const sample = c.getByRole("checkbox", { name: "Sample", exact: true });
  await expect(c.getByText(/Possible ID.*Sample/)).toBeVisible();
  await expect(sample).not.toBeChecked();
  await expect(c.getByLabel("SampleWeight")).toBeChecked();
  await sample.check();
  await c.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(c.getByLabel("Submitted definition")).toContainText('"name":"Sample"');
  await c.unmount();
  const edit = await mount(<MultivariateCorrelationHarness mode="saved" />);
  await expect(edit.getByRole("checkbox", { name: "Sample", exact: true })).toBeChecked();
});

test("Pearson findings emphasize uncertainty and show only one unadjusted p", async ({ mount }) => {
  const c = await mount(<MultivariateCorrelationHarness scenario="engineering" />);
  const table = c.getByRole("table", { name: "Pairwise inference", exact: true });
  await expect(table.getByRole("columnheader", { name: "Pearson r" })).toBeVisible();
  await expect(table.getByRole("columnheader")).toHaveCount(6);
  await expect(table.getByText(/1\.045e-28/i).first()).toBeVisible();
  await expect(c.getByText(/Pearson r = 0\.999531.*95%.*0\.998786.*0\.999819.*N = 20/)).toBeVisible();
  await expect(c.getByText(/Fit Y by X.*Clamping_Force_N.*Torque_Nm/)).toBeVisible();
  await expect(c.getByText(/Pairs can have different/)).not.toBeVisible();
  await c.getByRole("button", { name: "Method and assumptions" }).click();
  await expect(c.getByText(/Pairs can have different/)).toBeVisible();
});

test("rank results label Holm and keep missing-pair warnings visible", async ({ mount }) => {
  const c = await mount(<MultivariateCorrelationHarness scenario="rank" />);
  const table = c.getByRole("table", { name: "Pairwise inference", exact: true });
  await expect(table.getByRole("columnheader", { name: /Spearman/ })).toBeVisible();
  await expect(table.getByRole("columnheader", { name: /Adjusted p.*Holm/ })).toBeVisible();
  await expect(c.getByText(/Pairs can have different/)).toBeVisible();
  await expect(c.getByText(/Fit Y by X/)).toHaveCount(0);
});

test("selects roles and persists correlation method, missingness and multiplicity", async ({ mount }) => {
  const c = await mount(<MultivariateCorrelationHarness mode="dialog" />);
  await expect(c.getByText(/Table and Graph Builder filters do not apply/)).toBeVisible();
  await expect(c.getByRole("checkbox", { name: "Length", exact: true })).toBeChecked();
  await expect(c.getByRole("checkbox", { name: "Label", exact: true })).toHaveCount(0);
  await c.getByLabel("Method", { exact: true }).selectOption("kendall");
  await c.getByLabel("Missing values", { exact: true }).selectOption("listwise");
  await c.getByLabel("Multiple comparisons", { exact: true }).selectOption("holm");
  await c.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(c.getByRole("dialog")).toHaveCount(0);
  const definition = JSON.parse(await c.getByLabel("Submitted definition").innerText());
  expect(definition).toMatchObject({ method: "kendall", missingPolicy: "listwise", pAdjustment: "holm",
    variables: [{ columnId: "a", name: "Length" }, { columnId: "b", name: "Width" }] });
});

test("a replaced column requires explicit removal and reselection", async ({ mount }) => {
  const c = await mount(<MultivariateCorrelationHarness mode="replaced" />);
  const apply = c.getByRole("button", { name: "Apply", exact: true });
  await expect(apply).toBeDisabled();
  const missing = c.getByRole("checkbox", { name: "Missing column: Length" });
  await expect(missing).toBeChecked();
  await missing.click();
  await expect(missing).toHaveCount(0);
  await c.getByRole("checkbox", { name: "Length", exact: true }).check();
  await apply.click();
  await expect(c.getByLabel("Submitted definition")).toContainText('"columnId":"a"');
  await expect(c.getByLabel("Submitted definition")).not.toContainText('"deleted"');
});

test("failed Apply retains authored roles and settings", async ({ mount }) => {
  const c = await mount(<MultivariateCorrelationHarness mode="dialog" fail />);
  await c.getByLabel("Method", { exact: true }).selectOption("spearman");
  await c.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(c.getByRole("alert")).toContainText("Cannot save this project");
  await expect(c.getByRole("dialog")).toBeVisible();
  await expect(c.getByLabel("Method", { exact: true })).toHaveValue("spearman");
  await c.getByRole("checkbox", { name: "Width", exact: true }).uncheck();
  await expect(c.getByRole("button", { name: "Apply", exact: true })).toBeDisabled();
});

test("method notes are collapsed after visible inference and warnings", async ({ mount }) => {
  const c = await mount(<MultivariateCorrelationHarness />);
  await expect(c.getByRole("table", { name: "Pairwise inference", exact: true })).toBeVisible();
  await expect(c.getByRole("table", { name: "Pair counts", exact: true }).getByRole("row")).toHaveCount(4);
  const methods = c.getByRole("button", { name: "Method and assumptions", exact: true });
  await expect(methods).toHaveAttribute("aria-expanded", "false");
  await expect(c.getByText(/Unadjusted p-values/)).toBeVisible();
  await methods.click();
  await expect(methods).toHaveAttribute("aria-expanded", "true");
  await expect(c.getByText(/Fisher/)).toBeVisible();
});

test("scatterplot variable subset changes display, not the coefficient matrix", async ({ mount }) => {
  const c = await mount(<MultivariateCorrelationHarness />);
  await expect(c.getByRole("table", { name: "Correlation coefficients", exact: true }).getByRole("row")).toHaveCount(4);
  await c.getByRole("checkbox", { name: "Height", exact: true }).uncheck();
  await expect(c.getByRole("img", { name: "Length × Height", exact: true })).toHaveCount(0);
  await expect(c.getByRole("img", { name: "Length × Width", exact: true })).toBeVisible();
  await expect(c.getByRole("table", { name: "Correlation coefficients", exact: true }).getByRole("row")).toHaveCount(4);
});

for (const width of [1100, 460]) test(`correlation shared report fits ${width}px`, async ({ mount, page }, info) => {
  await page.setViewportSize({ width, height: 900 });
  const c = await mount(<MultivariateCorrelationHarness scenario="engineering" dark={width === 460} locale={width === 460 ? "zh-CN" : "en"} />);
  await expect(c.getByRole("table", { name: width === 460 ? "相关系数" : "Correlation coefficients", exact: true })).toBeVisible();
  await expect(c.getByText(/1\.045e-28/i).first()).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await page.screenshot({ path: info.outputPath(`correlation-${width}.png`), fullPage: true });
});
