import {test,expect} from "@playwright/experimental-ct-react";
import {FactorAnalysisHarness} from "./FactorAnalysisHarness";
test("factor extraction and rotation settings",async({mount})=>{
  const c=await mount(<FactorAnalysisHarness dialog />);
  await c.getByLabel("Extraction",{exact:true}).selectOption("principalAxis");
  await c.getByLabel("Rotation",{exact:true}).selectOption("none");
  await c.getByRole("button",{name:"Apply"}).click();
  await expect(c.getByRole("status")).toContainText('"extraction":"principalAxis"');
  await expect(c.getByRole("status")).toContainText('"rotation":"none"');
});
test("boundary estimates cannot be mistaken for a converged ML fit",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const c=await mount(<FactorAnalysisHarness />);
  await expect(c.getByText(/Heywood/)).toBeVisible();
  await expect(c.getByText(/did not converge/)).toBeVisible();
  await expect(c.getByRole("table",{name:"Estimated factor scores"})).toBeVisible();
  await expect(c.getByText(/χ²|p =/)).toHaveCount(0);
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true);
});
test("one-factor embed retains source rows without a second axis or editing",async({mount})=>{
  const c=await mount(<FactorAnalysisHarness single />);
  const scores=c.getByRole("table",{name:"Estimated factor scores"});
  await expect(scores.getByText("19",{exact:true})).toBeVisible();
  await expect(scores.getByText("F2",{exact:true})).toHaveCount(0);
  await expect(c.getByRole("button",{name:/Edit inputs/i})).toHaveCount(0);
});
