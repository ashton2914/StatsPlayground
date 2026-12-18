import {test,expect} from "@playwright/experimental-ct-react";
import {DiscriminantHarness} from "./DiscriminantHarness";
test("categorical group, QDA and empirical priors",async({mount})=>{
  const c=await mount(<DiscriminantHarness dialog />);
  await c.getByLabel("Method",{exact:true}).selectOption("qda");
  await c.getByLabel("Priors",{exact:true}).selectOption("empirical");
  await c.getByRole("button",{name:"Apply"}).click();
  await expect(c.getByRole("status")).toContainText('"method":"qda"');
  await expect(c.getByRole("status")).toContainText('"type":"empirical"');
});
test("infeasible validation leaves training and unknown predictions visible",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const c=await mount(<DiscriminantHarness />);
  await expect(c.getByText(/Too few rows/)).toBeVisible();
  await expect(c.getByRole("table",{name:"Training confusion matrix"})).toBeVisible();
  await expect(c.getByRole("table",{name:"Validation confusion matrix"})).toHaveCount(0);
  await expect(c.getByRole("table",{name:"Prediction only"})).toContainText("unknown");
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true);
});
