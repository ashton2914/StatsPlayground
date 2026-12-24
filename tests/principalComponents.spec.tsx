import { test, expect } from "@playwright/experimental-ct-react";
import { PrincipalComponentsHarness } from "./PrincipalComponentsHarness";

test("PCA persists basis and count", async ({mount}) => {
  const c = await mount(<PrincipalComponentsHarness dialog />);
  await c.getByLabel("Scaling", {exact:true}).selectOption("covariance");
  await c.getByLabel("Retention", {exact:true}).selectOption("count");
  await c.getByLabel("Components", {exact:true}).fill("1");
  await c.getByRole("button",{name:"Run PCA"}).click();
  await expect(c.getByRole("status")).toContainText('"basis":"covariance","retention":{"type":"count","count":1}');
});

test("PCA scope follows selections and preserves the edit action", async ({mount}) => {
  const c = await mount(<PrincipalComponentsHarness dialog target />);
  await expect(c.getByLabel("Scaling",{exact:true})).toHaveValue("correlation");
  for (const name of ["Temperature","Pressure","Mass","Humidity_at_the_chamber_outlet"]) await c.getByLabel(name,{exact:true}).check();
  await expect(c.getByText(/6 variables · 100 rows · Full worksheet/)).toBeVisible();
  await expect(c.getByText(/Table filters don’t apply/)).toBeVisible();
  const cancel = await c.getByRole("button",{name:"Cancel"}).boundingBox();
  const run = await c.getByRole("button",{name:"Run PCA"}).boundingBox();
  expect(cancel!.y).toBe(run!.y);
  await c.getByLabel("Mass",{exact:true}).uncheck();
  await expect(c.getByText(/5 variables · 100 rows/)).toBeVisible();
  await c.unmount();
  const edit = await mount(<PrincipalComponentsHarness dialog edit />);
  await expect(edit.getByRole("button",{name:"Apply",exact:true})).toBeVisible();
});

test("PCA distinguishes retention from linked axes and keeps rank in Details", async ({mount,page}) => {
  await page.setViewportSize({width:1440,height:900});
  const c = await mount(<PrincipalComponentsHarness target />);
  await expect(c.getByText(/4 retained · 2 shown/)).toBeInViewport();
  await expect(c.getByText(/95%.*96%/)).toBeVisible();
  await expect(c.getByText(/PC1.*Length.*Width.*PC2.*Temperature/)).toBeVisible();
  await expect(c.getByText(/excluded: 1/i)).toBeVisible();
  await expect(c.getByText(/Numerical rank/)).not.toBeVisible();
  const score = c.getByRole("img",{name:"Score plot",exact:true});
  const loading = c.getByRole("img",{name:"Loading plot",exact:true});
  await expect(score).toBeInViewport();
  expect((await score.boundingBox())!.y).toBe((await loading.boundingBox())!.y);
  await c.getByLabel("X",{exact:true}).selectOption("2");
  await expect(c.getByText(/PC3.*Pressure.*PC2.*Temperature/)).toBeVisible();
  await c.getByRole("button",{name:"Inspect plotted points"}).click();
  await expect(score).toContainText("Row ID: 11");
  await expect(loading).toContainText("Humidity_at_the_chamber_outlet");
  await expect(c.getByRole("img",{name:"Symmetric biplot"})).toHaveCount(0);
  await c.getByLabel("Show symmetric biplot").check();
  await expect(c.getByRole("img",{name:"Symmetric biplot"})).toBeVisible();
  await c.getByRole("button",{name:"Details",exact:true}).click();
  await expect(c.getByText(/Numerical rank: 6/)).toBeVisible();
  await expect(c.getByRole("table",{name:"Variance explained",exact:true})).toBeVisible();
});

test("PCA scope and first-run action fit a narrow Chinese dialog",async({mount,page})=>{
  await page.setViewportSize({width:460,height:720});
  const c=await mount(<PrincipalComponentsHarness dialog target locale="zh-CN" />);
  await expect(c.getByText(/2 个变量 · 100 行 · 整张工作表/)).toBeInViewport();
  await expect(c.getByRole("button",{name:"运行 PCA"})).toBeInViewport();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});

test("PCA shows distinct coordinates at narrow width", async ({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const c=await mount(<PrincipalComponentsHarness />);
  for(const name of ["Component coefficients","Correlation loadings","Row scores"])
    await expect(c.getByRole("table",{name,exact:true})).toBeVisible();
  await expect(c.getByText(/2 retained · 2 shown/)).toBeVisible();
  await expect(c.getByText(/95% target/)).toHaveCount(0);
  await c.getByRole("button",{name:"Details",exact:true}).click();
  for(const name of ["Scree and cumulative variance","Score plot","Loading plot"])
    await expect(c.getByRole("img",{name,exact:true})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});

test("one retained component cannot invent a second axis in embedded output",async({mount})=>{
  const c=await mount(<PrincipalComponentsHarness single />);
  await expect(c.getByText(/1 retained · 0 shown/)).toBeVisible();
  await expect(c.getByText(/Two retained components are required/)).toBeVisible();
  await expect(c.getByRole("img",{name:"Score plot"})).toHaveCount(0);
  await expect(c.getByRole("button",{name:/Edit inputs/i})).toHaveCount(0);
});
