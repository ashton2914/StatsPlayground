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

test("MSA legacy gauge dialog defaults Range and explicitly converts to SD REML",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<MsaGaugeDialogHarness />);
  await expect(component.getByRole("combobox",{name:"Chart Dispersion Type",exact:true})).toHaveValue("range");
  await component.getByRole("combobox",{name:"Chart Dispersion Type",exact:true}).selectOption("standardDeviation");
  await expect(component.getByRole("combobox",{name:"Variance estimator",exact:true})).toHaveValue("reml");
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const settings=JSON.parse(await component.getByLabel("Submitted MSA").innerText());
  expect(settings.chartDispersionType).toBe("standardDeviation");
  expect(settings.estimator).toBe("reml");
  expect(settings.calculationMode).toBe("dispersionMethodV1");
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});

test("MSA unrelated legacy edits retain omitted workflow and chart-only estimator",async({mount})=>{
  const component=await mount(<MsaGaugeDialogHarness />);
  await component.getByRole("spinbutton",{name:"Tolerance range (optional)",exact:true}).fill("25");
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const settings=JSON.parse(await component.getByLabel("Submitted MSA").innerText());
  expect(settings.calculationMode).toBeUndefined();
  expect(settings.chartDispersionType).toBeUndefined();
  expect(settings.estimator).toBe("reml");
  expect(settings.tolerance).toBe(25);
});

test("MSA has six study categories and dependent dispersion, design, six-model and estimator dropdowns",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<MsaGaugeDialogHarness legacy={false} />);
  const study=component.getByRole("combobox",{name:"Study",exact:true});
  await expect(study.locator("option")).toHaveText(["GR&R","Attribute R&R (ARR)","Linearity Study","Stability Analysis","Destructive Testing MSA (Nested)","Type I Gauge Study"]);
  const dispersion=component.getByRole("combobox",{name:"Chart Dispersion Type",exact:true});
  const model=component.getByRole("combobox",{name:"Random-effects model",exact:true});
  const estimator=component.getByRole("combobox",{name:"Variance estimator",exact:true});
  await expect(model.locator("option")).toHaveCount(6);
  expect(await component.getByRole("combobox").evaluateAll((els)=>els.slice(0,5).map((el)=>(el as HTMLSelectElement).value)))
    .toEqual(["grr","standardDeviation","crossed","crossed","reml"]);
  await dispersion.selectOption("range");
  await expect(component.getByText(/Average-and-Range: balanced/)).toBeVisible();
  await expect(model).toHaveCount(0);
  await expect(estimator).toHaveCount(0);
  await expect(component.getByRole("spinbutton",{name:"REML maximum iterations",exact:true})).toHaveCount(0);
  await dispersion.selectOption("standardDeviation");
  for(const name of ["main","crossed","twoFactorInteractions","nested"]){
    await model.selectOption(name);
    await expect(model).toHaveValue(name);
    await expect(component.getByRole("combobox",{name:"Third factor (C)",exact:true})).toHaveCount(0);
    await expect(estimator.locator("option")).toHaveCount(["crossed","nested"].includes(name)?2:1);
  }
  await model.selectOption("crossedThenNested");
  await expect(model.locator("option:checked")).toHaveText(/3 factors only/);
  await expect(component.getByRole("combobox",{name:"GR&R design",exact:true})).toHaveValue("expanded");
  await expect(component.getByRole("combobox",{name:"Third factor (C)",exact:true})).toBeVisible();
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeDisabled();
  await component.getByRole("combobox",{name:"Third factor (C)",exact:true}).selectOption("Third");
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeEnabled();
  await expect(estimator.locator("option")).toHaveCount(1);
  await model.selectOption("nestedThenCrossed");
  await dispersion.selectOption("range");
  await expect(component.getByRole("alert")).toHaveText(/Switch to Standard Deviation/);
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeDisabled();
  await dispersion.selectOption("standardDeviation");
  await expect(model).toHaveValue("nestedThenCrossed");
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const submitted=JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(submitted.study).toBe("expanded");
  expect(submitted.roles.third.name).toBe("Third");
  expect(submitted.settings.model).toBe("nestedThenCrossed");
});

test("MSA Range explicitly submits Average-and-Range rather than a relabeled REML",async({mount})=>{
  const component=await mount(<MsaGaugeDialogHarness legacy={false} />);
  await component.getByRole("combobox",{name:"Chart Dispersion Type",exact:true}).selectOption("range");
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const settings=JSON.parse(await component.getByLabel("Submitted MSA").innerText());
  expect(settings.estimator).toBe("averageRange");
  expect(settings.calculationMode).toBe("dispersionMethodV1");
});

test("MSA categories expose only applicable controls and EMS hides REML settings",async({mount})=>{
  const component=await mount(<MsaGaugeDialogHarness legacy={false} />);
  const study=component.getByRole("combobox",{name:"Study",exact:true});
  const estimator=component.getByRole("combobox",{name:"Variance estimator",exact:true});
  await estimator.selectOption("ems");
  await expect(component.getByRole("spinbutton",{name:"REML maximum iterations",exact:true})).toHaveCount(0);
  await estimator.selectOption("reml");
  await expect(component.getByRole("spinbutton",{name:"REML maximum iterations",exact:true})).toBeVisible();
  await study.selectOption("destructive");
  await expect(component.getByRole("combobox",{name:"Chart Dispersion Type",exact:true}).locator("option")).toHaveCount(1);
  await expect(component.getByRole("combobox",{name:"Random-effects model",exact:true})).toHaveValue("nested");
  await expect(component.getByText(/Destructive nested studies require Standard Deviation/)).toBeVisible();
  for(const value of ["attribute","linearityBias","stability","typeI"]){
    await study.selectOption(value);
    for(const name of ["Chart Dispersion Type","Random-effects model","Variance estimator","GR&R design"]){
      await expect(component.getByRole("combobox",{name,exact:true})).toHaveCount(0);
    }
  }
});

test("MSA localized dark narrow workflow retains dependent selection and keyboard focus",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<MsaGaugeDialogHarness legacy={false} locale="zh-CN" dark />);
  await expect(component.getByRole("combobox",{name:"研究类型",exact:true}).locator("option")).toHaveCount(6);
  await component.getByRole("combobox",{name:"随机效应模型",exact:true}).selectOption("crossedThenNested");
  await expect(component.getByRole("combobox",{name:"GR&R 设计",exact:true})).toHaveValue("expanded");
  await expect(component.getByRole("combobox",{name:"第三因子 (C)",exact:true})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});

for(const dispersionType of ["range","standardDeviation"] as const) {
  test(`MSA ${dispersionType} chart and singleton gaps at narrow width`,async({mount,page})=>{
    await page.setViewportSize({width:460,height:900});
    const component=await mount(<MsaViewHarness dispersionType={dispersionType} dark={dispersionType==="standardDeviation"} />);
    await component.getByRole("button",{name:"Diagnostics",exact:true}).click();
    const title=dispersionType==="range"?"Range chart":"Standard deviation chart";
    await expect(component.getByRole("img",{name:title,exact:true})).toBeVisible();
    await component.getByRole("button",{name:"Subgroup dispersion",exact:true}).click();
    await expect(component.getByText("At least two retained measurements are required.",{exact:true})).toBeVisible();
    const table=component.getByRole("table").filter({hasText:"P1"});
    await expect(table.getByText(dispersionType==="range"?"4":"2",{exact:true})).toBeVisible();
    expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
  });
}

test("MSA Chinese SD dispersion report stays contained at narrow width",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<MsaViewHarness locale="zh-CN" dispersionType="standardDeviation" />);
  await component.getByRole("button",{name:"诊断",exact:true}).click();
  await component.getByRole("button",{name:"子组离散值",exact:true}).click();
  await expect(component.getByRole("img",{name:"标准差图",exact:true})).toBeVisible();
  await expect(component.getByText("至少需要两个有效测量值。",{exact:true})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});

for(const study of ["crossed","advanced","expanded","attribute","linearityBias","stability","destructive","typeI"] as const) {
  test(`MSA ${study} core charts paint data and preserve navigation`,async({mount,page},testInfo)=>{
    const errors:string[]=[];
    page.on("pageerror",(error)=>errors.push(error.message));
    await page.setViewportSize({width:460,height:1000});
    const component=await mount(<MsaViewHarness study={study} dark />);
    const assertPainted = async() => {
      const canvases=component.locator(".analysis-msa-chart canvas");
      await expect(canvases.first()).toBeVisible();
      await expect.poll(async()=>canvases.evaluateAll((nodes)=>nodes.every((node)=>{
        const canvas=node as HTMLCanvasElement;
        const data=canvas.getContext("2d")?.getImageData(0,0,canvas.width,canvas.height).data;
        if(!data)return false;
        let colored=0;
        for(let i=0;i<data.length;i+=4)if(data[i+3]>100&&Math.max(data[i],data[i+1],data[i+2])-Math.min(data[i],data[i+1],data[i+2])>45)colored++;
        return colored>30;
      }))).toBe(true);
    };
    await assertPainted();
    if(["crossed","advanced","expanded","destructive"].includes(study)) {
      await component.getByRole("button",{name:"% study variation",exact:true}).click();
      await component.getByRole("button",{name:"Measurement pattern",exact:true}).click();
      await assertPainted();
      if(study==="expanded")await component.getByRole("combobox",{name:"Third factor (C)",exact:true}).selectOption("C2");
      await component.getByRole("button",{name:"Diagnostics",exact:true}).click();
      await assertPainted();
      const prefs=JSON.parse(await component.getByLabel("Saved chart preferences").innerText());
      expect(prefs.section).toBe("diagnostics");expect(prefs.percentage).toBe("studyPercent");
      if(study==="expanded")expect(prefs.facet).toBe("C2");
    } else if(study==="attribute") {
      await component.getByRole("button",{name:"Diagnostics",exact:true}).click();
      await expect(component.getByRole("img",{name:"Reference × rating counts",exact:true})).toBeVisible();
      await assertPainted();
    }
    expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
    expect(errors).toEqual([]);
    await page.screenshot({path:testInfo.outputPath(`${study}-core-dark-narrow.png`),fullPage:true});
  });
}

for (const dark of [false, true]) {
  test(`MSA core chart selection stays visible and highlighted in ${dark ? "dark" : "light"} theme`, async ({ mount, page }) => {
    await page.setViewportSize({ width: 460, height: 1000 });
    const component = await mount(<MsaViewHarness study="crossed" dark={dark} />);
    const sections = component.getByRole("group", { name: "Core charts", exact: true });
    const metrics = component.getByRole("group", { name: "Percentage display", exact: true });
    const overview = sections.getByRole("button", { name: "Overview", exact: true });
    const pattern = sections.getByRole("button", { name: "Measurement pattern", exact: true });
    const diagnostics = sections.getByRole("button", { name: "Diagnostics", exact: true });
    const contribution = metrics.getByRole("button", { name: "% contribution", exact: true });
    const study = metrics.getByRole("button", { name: "% study variation", exact: true });
    const appearance = (button: typeof overview) => button.evaluate((element) => {
      const style = getComputedStyle(element);
      return { background: style.backgroundColor, color: style.color, border: style.borderTopColor, weight: style.fontWeight };
    });
    for (const button of [overview, pattern, diagnostics, contribution, study]) await expect(button).toBeVisible();
    await expect(overview).toHaveAttribute("aria-pressed", "true");
    await expect(contribution).toHaveAttribute("aria-pressed", "true");
    const selected = await appearance(overview);
    const inactive = await appearance(pattern);
    expect(selected.background).not.toBe(inactive.background);
    expect(selected.border).not.toBe(inactive.border);
    expect(selected.color).not.toBe(selected.background);
    expect(Number(selected.weight)).toBeGreaterThan(Number(inactive.weight));
    await study.click();
    await expect(study).toHaveAttribute("aria-pressed", "true");
    await expect(contribution).toHaveAttribute("aria-pressed", "false");
    expect(await appearance(study)).toEqual(selected);
    await overview.focus();
    await page.keyboard.press("Tab");
    await expect(pattern).toBeFocused();
    await expect(pattern).toHaveCSS("outline-style", "solid");
    await page.keyboard.press("Enter");
    await expect(pattern).toHaveAttribute("aria-pressed", "true");
    await expect(overview).toHaveAttribute("aria-pressed", "false");
    expect(await appearance(pattern)).toEqual(selected);
    for (const button of [overview, pattern, diagnostics]) await expect(button).toBeVisible();
    await overview.click();
    await expect(study).toHaveAttribute("aria-pressed", "true");
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  });
}

for (const chartSaveFailure of ["beforeUpdate", "afterUpdate"] as const) {
  test(`MSA chart save failure ${chartSaveFailure} stays inline and retries without a popup`, async ({ mount, page }) => {
    const dialogs: string[] = [];
    const errors: string[] = [];
    page.on("dialog", async (dialog) => { dialogs.push(dialog.message()); await dialog.dismiss(); });
    page.on("pageerror", (error) => errors.push(error.message));
    await page.setViewportSize({ width: 460, height: 1000 });
    const component = await mount(<MsaViewHarness study="attribute" chartSaveFailure={chartSaveFailure} dark />);
    await component.getByRole("button", { name: "Diagnostics", exact: true }).click();
    await expect(component.getByRole("alert")).toHaveText("The chart is shown, but its view preference could not be saved. Retry here, or retry saving the project.");
    await expect(component.getByRole("img", { name: "Reference × rating counts", exact: true })).toBeVisible();
    await expect(component.getByRole("button", { name: "Diagnostics", exact: true })).toHaveAttribute("aria-pressed", "true");
    await expect(component.getByLabel("Chart preference save attempts")).toHaveText("1");
    await component.getByRole("button", { name: "Retry chart save", exact: true }).click();
    await expect(component.getByRole("alert")).toHaveCount(0);
    await expect(component.getByLabel("Chart preference save attempts")).toHaveText("2");
    await expect(component.getByLabel("Saved chart preferences")).toContainText('"section":"diagnostics"');
    await component.getByRole("button", { name: "Diagnostics", exact: true }).click();
    await expect(component.getByLabel("Chart preference save attempts")).toHaveText("2");
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    expect(dialogs).toEqual([]);
    expect(errors).toEqual([]);
  });
}

test("MSA pending chart saves keep the chosen chart visible and prevent duplicate updates", async ({ mount }) => {
  const component = await mount(<MsaViewHarness study="attribute" holdChartSave />);
  await component.getByRole("button", { name: "Diagnostics", exact: true }).click();
  await expect(component.getByRole("status", { name: "", exact: true })).toHaveText("Saving chart preferences…");
  await expect(component.getByRole("button", { name: "Overview", exact: true })).toBeDisabled();
  await expect(component.getByRole("combobox", { name: "Operator / rater (A)", exact: true })).toBeDisabled();
  await expect(component.getByRole("img", { name: "Reference × rating counts", exact: true })).toBeVisible();
  await component.getByRole("button", { name: "Finish chart save", exact: true }).click();
  await expect(component.getByRole("status", { name: "", exact: true })).toHaveCount(0);
  await expect(component.getByRole("button", { name: "Overview", exact: true })).toBeEnabled();
  await expect(component.getByLabel("Chart preference save attempts")).toHaveText("1");
});

test("MSA reopened Chinese dark chart preferences select the saved facet and section",async({mount,page},testInfo)=>{
  await page.setViewportSize({width:460,height:1000});
  const component=await mount(<MsaViewHarness study="expanded" locale="zh-CN" dark persisted={{section:"pattern",facet:"C2",percentage:"studyPercent"}} />);
  await expect(component.getByRole("combobox",{name:"第三因子 (C)",exact:true})).toHaveValue("C2");
  await expect(component.getByRole("img",{name:"按操作员比较零件均值",exact:true})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
  await page.screenshot({path:testInfo.outputPath("expanded-core-zh-dark-narrow.png"),fullPage:true});
});
