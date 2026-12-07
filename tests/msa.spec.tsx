import { expect,test } from "@playwright/experimental-ct-react";
import { MsaAttributeDialogHarness, MsaGaugeDialogHarness, MsaViewHarness } from "./MsaViewHarness";

for(const width of [1100,460]) {
  test(`MSA shared report and finite graph at ${width}px`,async({mount,page})=>{
    await page.setViewportSize({width,height:900});
    const component=await mount(<MsaViewHarness />);
    await expect(component.getByText("Cgk",{exact:true})).toBeVisible();
    await expect(component.locator("canvas")).toBeVisible();
    await expect(component.locator("[data-msa-report]")).toBeVisible();
    const overflow=await page.evaluate(()=>document.documentElement.scrollWidth>window.innerWidth);
    expect(overflow).toBe(false);
    const painted=await component.locator("canvas").evaluate((node)=>{
      const c=(node as HTMLCanvasElement).getContext("2d");
      return c?.getImageData(0,0,(node as HTMLCanvasElement).width,(node as HTMLCanvasElement).height).data.some((n,i)=>i%4===3&&n>0);
    });
    expect(painted).toBe(true);
    await component.getByRole("button",{name:"Show/hide excluded rows"}).click();
    await expect(component.getByText("Missing role value",{exact:true})).toBeVisible();
  });
}
test("MSA dark narrow report keeps shared tables contained",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<MsaViewHarness dark />);
  await expect(component.getByText("Cg",{exact:true})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.dataset.theme)).toBe("dark");
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});
test("MSA Chinese report uses translated metrics",async({mount})=>{
  const component=await mount(<MsaViewHarness locale="zh-CN" />);
  await expect(component.getByText("偏倚",{exact:true})).toBeVisible();
  await expect(component.getByText(/样本标准差/)).toBeVisible();
});

test("MSA attribute studies can start from an entirely categorical dataset", async ({ mount }) => {
  const component = await mount(<MsaAttributeDialogHarness />);
  await expect(component.getByRole("combobox", { name: "Study", exact: true })).toHaveValue("attribute");
  await expect(component.getByRole("combobox", { name: "Measurement / rating", exact: true })).toHaveValue("Rating");
  await expect(component.getByRole("combobox", { name: "Part / item", exact: true })).toHaveValue("Item");
  await expect(component.getByRole("combobox", { name: "Operator / rater (A)", exact: true })).toHaveValue("Rater");
  await expect(component.getByRole("button", { name: "Apply", exact: true })).toBeEnabled();
  await expect(component.getByRole("radio")).toHaveCount(0);
});

test("MSA legacy gauge dialog defaults Range and persists SD without changing REML",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<MsaGaugeDialogHarness />);
  await expect(component.getByRole("radio",{name:"Range",exact:true})).toBeChecked();
  await component.getByRole("radio",{name:"Standard Deviation",exact:true}).check();
  await expect(component.getByRole("combobox",{name:"Variance estimator",exact:true})).toHaveValue("reml");
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const settings=JSON.parse(await component.getByLabel("Submitted MSA").innerText());
  expect(settings.chartDispersionType).toBe("standardDeviation");
  expect(settings.estimator).toBe("reml");
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});

for(const dispersionType of ["range","standardDeviation"] as const) {
  test(`MSA ${dispersionType} chart and singleton gaps at narrow width`,async({mount,page})=>{
    await page.setViewportSize({width:460,height:900});
    const component=await mount(<MsaViewHarness dispersionType={dispersionType} dark={dispersionType==="standardDeviation"} />);
    const title=dispersionType==="range"?"Range chart":"Standard deviation chart";
    await expect(component.getByRole("img",{name:title,exact:true})).toBeVisible();
    await expect(component.getByText("At least two retained measurements are required.",{exact:true})).toBeVisible();
    const table=component.getByRole("table").filter({hasText:"P1"});
    await expect(table.getByText(dispersionType==="range"?"4":"2",{exact:true})).toBeVisible();
    expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
  });
}

test("MSA Chinese SD dispersion report stays contained at narrow width",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<MsaViewHarness locale="zh-CN" dispersionType="standardDeviation" />);
  await expect(component.getByRole("img",{name:"标准差图",exact:true})).toBeVisible();
  await expect(component.getByText("至少需要两个有效测量值。",{exact:true})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});
