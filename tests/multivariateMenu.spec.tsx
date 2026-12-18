import { expect, test } from "@playwright/experimental-ct-react";
import { MultivariateMenuHarness } from "./MultivariateMenuHarness";

test("Analyze opens the selected multivariate action and dismisses the menu", async ({ mount, page }) => {
  const c = await mount(<MultivariateMenuHarness />);
  await page.getByRole("button", { name: "Analyze" }).click();
  await page.getByRole("menuitem", { name: "Multivariate", exact: true }).hover();
  await page.getByRole("menuitem", { name: "Correlation Analysis", exact: true }).click();
  await expect(c.locator("output")).toHaveText("multivariateCorrelation");
  await expect(page.getByRole("menu")).toHaveCount(0);
});
