import { test,expect } from "@playwright/experimental-ct-react";
import { PartialLeastSquaresHarness } from "./PartialLeastSquaresHarness";

test("PLS roles, scaling and validation settings persist",async({mount})=>{
  const c=await mount(<PartialLeastSquaresHarness dialog />);
  await c.getByLabel("Scale Y",{exact:true}).uncheck();
  await c.getByLabel("Validation",{exact:true}).selectOption("none");
  await expect(c.getByRole("button",{name:"Apply"})).toBeDisabled();
  await c.getByLabel("Components",{exact:true}).selectOption("fixed");
  await c.getByRole("button",{name:"Apply"}).click();
  await expect(c.getByRole("status")).toContainText('"scaleY":false');
  await expect(c.getByRole("status")).toContainText('"validation":{"type":"none"}');
});

test("PLS separates training from prediction-only rows and unavailable CV",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const c=await mount(<PartialLeastSquaresHarness />);
  await expect(c.getByRole("table",{name:"Prediction only"})).toContainText("19");
  await expect(c.getByRole("table",{name:"Training fit"})).not.toContainText("19");
  await expect(c.getByText(/Validation is off/)).toBeVisible();
  await expect(c.getByRole("img",{name:"Variable importance"})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true);
});
