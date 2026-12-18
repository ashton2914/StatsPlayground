import { expect, test } from "@playwright/experimental-ct-react";
import { MultivariateMenuHarness } from "./MultivariateMenuHarness";

for (const [label,kind] of [
  ["Correlation Analysis","multivariateCorrelation"], ["Principal Component Analysis","principalComponents"],
  ["Partial Least Squares","partialLeastSquares"], ["Discriminant Analysis","discriminant"], ["Factor Analysis","factorAnalysis"],
]) test(`Analyze opens ${label} and dismisses the menu`, async ({ mount, page }) => {
  const c = await mount(<MultivariateMenuHarness />);
  await page.getByRole("button", { name: "Analyze" }).click();
  await page.getByRole("menuitem", { name: "Multivariate", exact: true }).hover();
  await page.getByRole("menuitem", { name: label, exact: true }).click();
  await expect(c.locator("output")).toHaveText(kind);
  await expect(page.getByRole("menu")).toHaveCount(0);
});
