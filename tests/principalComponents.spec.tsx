import { test, expect } from "@playwright/experimental-ct-react";
import { PrincipalComponentsHarness } from "./PrincipalComponentsHarness";

test("PCA persists basis and count", async ({mount}) => {
  const c = await mount(<PrincipalComponentsHarness dialog />);
  await c.getByLabel("Basis", {exact:true}).selectOption("covariance");
  await c.getByLabel("Retention", {exact:true}).selectOption("count");
  await c.getByLabel("Components", {exact:true}).fill("1");
  await c.getByRole("button",{name:"Apply"}).click();
  await expect(c.getByRole("status")).toContainText('"basis":"covariance","retention":{"type":"count","count":1}');
});

test("PCA shows distinct coordinates at narrow width", async ({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const c=await mount(<PrincipalComponentsHarness />);
  for(const name of ["Component coefficients","Correlation loadings","Row scores"])
    await expect(c.getByRole("table",{name,exact:true})).toBeVisible();
  for(const name of ["Scree and cumulative variance","Score plot","Loading plot","Symmetric biplot"])
    await expect(c.getByRole("img",{name,exact:true})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});

test("one retained component cannot invent a second axis in embedded output",async({mount})=>{
  const c=await mount(<PrincipalComponentsHarness single />);
  await expect(c.getByText(/Two retained components are required/)).toBeVisible();
  await expect(c.getByRole("img",{name:"Score plot"})).toHaveCount(0);
  await expect(c.getByRole("button",{name:/Edit inputs/i})).toHaveCount(0);
});
