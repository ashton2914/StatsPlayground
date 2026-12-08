import { expect,test } from "@playwright/experimental-ct-react";
import { ControlChartHarness } from "./ControlChartHarness";

test("core chart selector exposes the correct roles and all eight choices",async({mount})=>{
  const component=await mount(<ControlChartHarness mode="dialog" />);
  const type=component.getByRole("combobox",{name:"Chart type",exact:true});
  await expect(type.locator("option")).toHaveCount(8);
  await expect(type).toHaveValue("imr");
  await expect(component.getByRole("combobox",{name:"Subgroup ID",exact:true})).toHaveCount(0);
  await type.selectOption("xbarR");
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeDisabled();
  await component.getByRole("combobox",{name:"Subgroup ID",exact:true}).selectOption("Group");
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeEnabled();
  await type.selectOption("p");
  await expect(component.getByRole("combobox",{name:"Subgroup ID",exact:true})).toHaveCount(0);
  await expect(component.getByRole("spinbutton",{name:"Constant sample size / opportunity",exact:true})).toBeVisible();
  await component.getByRole("combobox",{name:"Sample size / opportunity column",exact:true}).selectOption("Inspected");
  await expect(component.getByRole("spinbutton")).toHaveCount(0);
  await type.selectOption("c");
  await expect(component.getByRole("combobox",{name:"Sample size / opportunity column",exact:true})).toHaveCount(0);
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const submitted=JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(submitted.chartType).toBe("c");
  expect(submitted.subgroup).toBeNull();
  expect(submitted.sampleSizeColumn).toBeNull();
});

test("X-bar S submits distinct grouping and chronological order",async({mount})=>{
  const component=await mount(<ControlChartHarness mode="dialog" />);
  await component.getByRole("combobox",{name:"Chart type",exact:true}).selectOption("xbarS");
  await component.getByRole("combobox",{name:"Subgroup ID",exact:true}).selectOption("Group");
  await component.getByRole("combobox",{name:"Order column (optional)",exact:true}).selectOption("Order");
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const submitted=JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(submitted.chartType).toBe("xbarS");
  expect(submitted.subgroup).toEqual({name:"Group",type:"nominal"});
  expect(submitted.order.name).toBe("Order");
});

test("keyboard focus stays in the dialog and Escape cancels without submitting",async({mount,page})=>{
  const component=await mount(<ControlChartHarness mode="dialog" />);
  await expect(component.getByRole("textbox")).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(component.getByRole("textbox")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(component.getByRole("dialog")).toHaveCount(0);
  await expect(component.getByLabel("Submitted definition")).toHaveText("cancelled");
});

test("save failures stay inline and retain chart inputs",async({mount})=>{
  const component=await mount(<ControlChartHarness mode="dialog" fail />);
  await component.getByRole("combobox",{name:"Chart type",exact:true}).selectOption("u");
  await component.getByRole("spinbutton",{name:"Constant sample size / opportunity",exact:true}).fill("2.5");
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  await expect(component.getByRole("alert")).toContainText("Cannot save this project");
  await expect(component.getByRole("combobox",{name:"Chart type",exact:true})).toHaveValue("u");
  await expect(component.getByRole("spinbutton")).toHaveValue("2.5");
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeEnabled();
});

for(const width of [1100,460]) test(`core graphs paint and stay contained at ${width}px`,async({mount,page})=>{
  await page.setViewportSize({width,height:900});
  const component=await mount(<ControlChartHarness dark={width===460} />);
  await expect(component.locator("[data-control-chart-report]")).toBeVisible();
  await expect(component.locator("canvas")).toHaveCount(2);
  for(const canvas of await component.locator("canvas").all()) expect(await canvas.evaluate((node)=>{
    const element=node as HTMLCanvasElement;
    return element.getContext("2d")?.getImageData(0,0,element.width,element.height).data.some((n,i)=>i%4===3&&n>0);
  })).toBe(true);
  await component.getByRole("button",{name:"Show / hide chart data",exact:true}).click();
  await expect(component.getByRole("button",{name:"Chart data",exact:true})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});

test("Run Chart discloses median-only semantics",async({mount})=>{
  const component=await mount(<ControlChartHarness chartType="run" />);
  await expect(component.getByText(/without control limits, run tests/)).toBeVisible();
  await expect(component.locator("canvas")).toHaveCount(1);
});

test("localized narrow dark dialog fits without horizontal scrolling",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<ControlChartHarness mode="dialog" locale="zh-CN" dark />);
  await expect(component.getByRole("dialog",{name:"控制图",exact:true})).toBeVisible();
  await component.getByRole("combobox",{name:"控制图类型",exact:true}).selectOption("xbarS");
  await expect(component.getByRole("combobox",{name:"子组 ID",exact:true})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});
