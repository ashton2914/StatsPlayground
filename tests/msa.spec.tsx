import { expect,test } from "@playwright/experimental-ct-react";
import { MsaAttributeDialogHarness, MsaGaugeDialogHarness, MsaViewHarness } from "./MsaViewHarness";

test("MSA rejects duplicate roles before submission and applies corrected inputs",async({mount})=>{
  const component=await mount(<MsaGaugeDialogHarness legacy={false} closeOnSubmit />);
  await component.getByRole("combobox",{name:"Part / item",exact:true}).selectOption("Operator");
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  await expect(component.getByRole("alert")).toContainText("distinct");
  await expect(component.getByLabel("Submitted definition")).toBeEmpty();
  await component.getByRole("combobox",{name:"Part / item",exact:true}).selectOption("Part");
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  await expect(component.getByRole("dialog")).toHaveCount(0);
  await expect(component.getByLabel("Submitted definition")).toContainText('"name":"Part"');
});

test("MSA save failure exposes its cause beside Apply and allows retry",async({mount,page})=>{
  await page.setViewportSize({width:900,height:640});
  const component=await mount(<MsaGaugeDialogHarness legacy={false} failFirstSave closeOnSubmit />);
  await component.getByText("Analysis settings",{exact:true}).click();
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const error=component.getByRole("alert");
  await expect(error).toContainText("MSA roles must reference distinct nonempty columns");
  await expect(error).toBeInViewport();
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeEnabled();
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  await expect(component.getByRole("dialog")).toHaveCount(0);
});

test("Type I assessment separates capability, endpoint change, trend and unavailable hysteresis", async ({mount})=>{
  const component = await mount(<MsaViewHarness />);
  const assessment = component.getByRole("region",{name:"Capability assessment",exact:true});
  await expect(assessment).toContainText("Fail");
  await expect(assessment).toContainText("1.33");
  await expect(component.locator("[data-msa-report] > section").first()).toHaveAttribute("aria-label","Capability assessment");
  await expect(component.getByText("N/A — paired approach-direction data required", {exact:true})).toBeVisible();
  await expect(component.getByRole("rowheader",{name:"Endpoint change (last−first)",exact:true})).toBeVisible();
  await expect(component.getByRole("rowheader",{name:"Linear trend per observation",exact:true})).toBeVisible();
  await expect(component.getByRole("img",{name:"Measurement sequence",exact:true})).toBeVisible();
  await expect(component.getByText(/Cg measures repeatability; Cgk also penalizes absolute bias/)).toBeVisible();
  await expect(component.getByRole("button",{name:"Distribution diagnostics",exact:true})).toHaveAttribute("aria-expanded","false");
  await component.getByRole("button",{name:"Distribution diagnostics",exact:true}).click();
  await expect(component.getByRole("img",{name:"Normal Q–Q plot",exact:true})).toBeVisible();
});

test("Type I missing tolerance cannot imply capability acceptance", async ({mount})=>{
  const component = await mount(<MsaViewHarness missingTolerance />);
  const assessment = component.getByRole("region",{name:"Capability assessment",exact:true});
  await expect(assessment).toContainText("Not assessed");
  await expect(assessment).toContainText("Full tolerance");
});

test("Type I boundary indices do not round into the displayed Pass region",async({mount})=>{
  const component = await mount(<MsaViewHarness boundaryIndices />);
  const assessment = component.getByRole("region",{name:"Capability assessment",exact:true});
  await expect(assessment).toContainText("Conditional");
  await expect(assessment.getByRole("rowheader",{name:"Cg",exact:true}).locator("..")).toContainText("1.3299999");
});

test("Type I inputs expose tolerance and validate persisted acceptance criteria", async ({mount})=>{
  const component = await mount(<MsaGaugeDialogHarness legacy={false} method="typeI" />);
  await expect(component.getByRole("spinbutton",{name:"Tolerance (USL − LSL)",exact:true})).toBeVisible();
  const pass = component.getByRole("spinbutton",{name:"Pass minimum (Cg and Cgk)",exact:true});
  await expect(pass).toHaveValue("1.33");
  await component.getByRole("spinbutton",{name:"Reference value",exact:true}).fill("10");
  await pass.fill("0.5");
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  await expect(component.getByRole("alert")).toContainText("Pass minimum");
  await pass.fill("1.5");
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  await expect(component.getByLabel("Submitted MSA")).toContainText('"passMinimum":1.5');
  const {typeICriteria} = JSON.parse(await component.getByLabel("Submitted MSA").innerText());
  await component.unmount();
  const edited = await mount(<MsaGaugeDialogHarness legacy={false} method="typeI" typeICriteria={typeICriteria} />);
  await expect(edited.getByRole("spinbutton",{name:"Pass minimum (Cg and Cgk)",exact:true})).toHaveValue("1.5");
  await edited.getByRole("combobox",{name:"MSA Method",exact:true}).selectOption("grr");
  await edited.getByRole("button",{name:"Apply",exact:true}).click();
  expect(JSON.parse(await edited.getByLabel("Submitted MSA").innerText()).typeICriteria).toBeUndefined();
});

test("Type I Chinese dark narrow diagnostics retain readable tables and charts",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component = await mount(<MsaViewHarness locale="zh-CN" dark />);
  await expect(component.getByRole("region",{name:"能力判定",exact:true})).toContainText("不通过");
  await expect(component.getByText("不适用 — 需要成对的接近方向数据",{exact:true})).toBeVisible();
  await component.getByRole("button",{name:"分布诊断",exact:true}).click();
  await expect(component.getByRole("img",{name:"正态 Q–Q 图",exact:true})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});

test("MSA method notes start collapsed after statistics and exclusions",async({mount})=>{
  const component=await mount(<MsaViewHarness />);
  const methods=component.getByRole("button",{name:"Method and assumptions",exact:true});
  await expect(methods).toHaveAttribute("aria-expanded","false");
  await expect(component.locator("[data-msa-report] > section").last().getByRole("button").first()).toHaveText(/Method and assumptions/);
  await expect(component.getByRole("button",{name:"Summary statistics",exact:true})).toBeVisible();
  await methods.click();
  await expect(methods).toHaveAttribute("aria-expanded","true");
  await expect(component.getByText(/Retained observations:/)).toBeVisible();
});

test("EMP shift profiler is lazy and cancels work when its frame closes",async({mount})=>{
  const component=await mount(<MsaViewHarness study="crossed" method="emp" advancedEmp holdProfiles />);
  await expect(component.getByRole("button",{name:"Shift Detection Profiler",exact:true})).toBeVisible();
  await expect(component.getByLabel("Shift profile requests")).toHaveText("0");
  await component.getByRole("button",{name:"Shift Detection Profiler",exact:true}).click();
  await expect(component.getByLabel("Shift profile requests")).toHaveText("1");
  const methods=component.getByRole("button",{name:"Shift Detection Profiler",exact:true}).locator("..").getByRole("button",{name:"Method and assumptions",exact:true});
  await expect(methods).toHaveAttribute("aria-expanded","false");
  await methods.click();
  await expect(component.getByLabel("Shift profile requests")).toHaveText("1");
  await component.getByRole("button",{name:"Shift Detection Profiler",exact:true}).click();
  await expect(component.getByLabel("Shift profile cancellations")).toHaveText("1");
  await component.getByRole("button",{name:"Finish shift profile 1",exact:true}).click();
  await expect(component.getByRole("rowheader",{name:"Detection probability",exact:true})).toHaveCount(0);
});

test("EMP shift profiler masks rapid edits and reused-generation dataset replacement",async({mount})=>{
  const component=await mount(<MsaViewHarness study="crossed" method="emp" advancedEmp holdProfiles />);
  await component.getByRole("button",{name:"Shift Detection Profiler",exact:true}).click();
  await expect(component.getByLabel("Shift profile requests")).toHaveText("1");
  await component.getByRole("spinbutton",{name:"Mean shift",exact:true}).fill("1");
  await expect(component.getByLabel("Shift profile requests")).toHaveText("2");
  await component.getByRole("button",{name:"Finish shift profile 1",exact:true}).click();
  await expect(component.getByRole("rowheader",{name:"Detection probability",exact:true})).toHaveCount(0);
  await component.getByRole("button",{name:"Replace profiler dataset",exact:true}).click();
  const frame=component.getByRole("button",{name:"Shift Detection Profiler",exact:true});
  await expect(frame).toHaveAttribute("aria-expanded","false");
  await frame.click();
  await expect(component.getByLabel("Shift profile requests")).toHaveText("3");
  await expect(component.getByRole("spinbutton",{name:"Mean shift",exact:true})).toHaveValue("0");
  await component.getByRole("button",{name:"Finish shift profile 2",exact:true}).click();
  await expect(component.getByRole("rowheader",{name:"Detection probability",exact:true})).toHaveCount(0);
  await component.getByRole("button",{name:"Finish shift profile 3",exact:true}).click();
  await expect(component.getByRole("rowheader",{name:"Detection probability",exact:true})).toBeVisible();
});

test("EMP shift profiler preserves a post-update save failure and displays a server curve",async({mount})=>{
  const component=await mount(<MsaViewHarness study="crossed" method="emp" advancedEmp chartSaveFailure="afterUpdate" />);
  await component.getByRole("button",{name:"Shift Detection Profiler",exact:true}).click();
  await component.getByRole("spinbutton",{name:"Mean shift",exact:true}).fill("1");
  await component.getByRole("checkbox",{name:"Probability profile curve",exact:true}).check();
  await expect(component.getByRole("img",{name:"Probability profile curve",exact:true})).toBeVisible();
  await component.getByRole("button",{name:"Save profiler settings",exact:true}).click();
  await expect(component.getByText("Could not save profiler settings.",{exact:true})).toBeVisible();
  await expect(component.getByRole("spinbutton",{name:"Mean shift",exact:true})).toHaveValue("1");
  await component.getByRole("button",{name:"Retry profiler save",exact:true}).click();
  await expect(component.getByText("Could not save profiler settings.",{exact:true})).toHaveCount(0);
  await expect(component.getByLabel("Saved EMP profiler settings")).toContainText('"curve"');
});

test("EMP shift profiler previews inputs without persisting and saves through the analysis revision", async ({mount,page})=>{
  await page.setViewportSize({width:460,height:1000});
  const component = await mount(<MsaViewHarness study="crossed" method="emp" advancedEmp dark />);
  await component.getByRole("button",{name:"Shift Detection Profiler",exact:true}).click();
  await expect(component.getByRole("spinbutton",{name:"Subgroup count",exact:true})).toHaveValue("10");
  await expect(component.getByRole("checkbox",{name:"Rule 1",exact:true})).toBeChecked();
  await expect(component.getByRole("checkbox",{name:"Rule 2",exact:true})).not.toBeChecked();
  await expect(component.getByRole("rowheader",{name:"Detection probability",exact:true})).toBeVisible();
  await component.getByRole("spinbutton",{name:"Mean shift",exact:true}).fill("1");
  await expect(component.getByLabel("Shift profile requests")).toHaveText("2");
  await expect(component.getByLabel("Saved EMP profiler settings")).toHaveText("");
  await component.getByRole("button",{name:"Save profiler settings",exact:true}).click();
  await expect(component.getByLabel("Saved EMP profiler settings")).toContainText('"meanShift":1');
  const width=await page.evaluate(()=>({
    fits:document.documentElement.scrollWidth <= window.innerWidth,
    overflow:Array.from(document.querySelectorAll("*")).filter((element)=>element.getBoundingClientRect().right>window.innerWidth)
      .slice(-8).map((element)=>({tag:element.tagName,className:element.className,label:element.getAttribute("aria-label")})),
  }));
  expect(width.fits,JSON.stringify(width.overflow)).toBe(true);
});

test("EMP shift profiler keeps failed save inputs and retries",async({mount})=>{
  const component = await mount(<MsaViewHarness study="crossed" method="emp" advancedEmp chartSaveFailure="beforeUpdate" />);
  await component.getByRole("button",{name:"Shift Detection Profiler",exact:true}).click();
  await component.getByRole("spinbutton",{name:"Mean shift",exact:true}).fill("1");
  await component.getByRole("button",{name:"Save profiler settings",exact:true}).click();
  await expect(component.getByText("Could not save profiler settings.",{exact:true})).toBeVisible();
  await expect(component.getByRole("spinbutton",{name:"Mean shift",exact:true})).toHaveValue("1");
  await component.getByRole("spinbutton",{name:"Mean shift",exact:true}).fill("2");
  await expect(component.getByRole("spinbutton",{name:"Mean shift",exact:true})).toHaveValue("2");
  await component.getByRole("button",{name:"Retry profiler save",exact:true}).click();
  await expect(component.getByLabel("Saved EMP profiler settings")).toContainText('"meanShift":2');
  await expect(component.getByLabel("Chart preference save attempts")).toHaveText("2");
});

test("EMP shift profiler read-only reports cannot edit or save definitions",async({mount})=>{
  const component = await mount(<MsaViewHarness study="crossed" method="emp" advancedEmp readOnly />);
  await component.getByRole("button",{name:"Shift Detection Profiler",exact:true}).click();
  await expect(component.getByRole("spinbutton",{name:"Mean shift",exact:true})).toHaveAttribute("readonly","");
  await expect(component.getByRole("checkbox",{name:"Rule 2",exact:true})).toBeDisabled();
  await expect(component.getByRole("button",{name:"Save profiler settings",exact:true})).toHaveCount(0);
  await expect(component.getByRole("rowheader",{name:"False-alarm probability",exact:true})).toBeVisible();
});

test("EMP misclassification distinguishes joint from conditional probabilities and states its basis", async ({ mount, page }) => {
  await page.setViewportSize({ width: 460, height: 900 });
  const component = await mount(<MsaViewHarness study="crossed" method="emp" advancedEmp dark />);
  await component.getByRole("button", { name: "Misclassification Probabilities", exact: true }).click();
  await expect(component.getByRole("rowheader", { name: "P(true good, measured bad)", exact: true })).toBeVisible();
  await expect(component.getByRole("rowheader", { name: "P(measured bad | true good)", exact: true })).toBeVisible();
  await expect(component.getByText("0.136006", { exact: true })).toBeVisible();
  await expect(component.getByText(/Independent normal true-part and measurement-error model/)).toHaveCount(0);
  const methods=component.getByRole("button",{name:"Misclassification Probabilities",exact:true}).locator("..").getByRole("button",{name:"Method and assumptions",exact:true});
  await expect(methods).toHaveAttribute("aria-expanded","false");
  await methods.click();
  await expect(component.getByText(/Independent normal true-part and measurement-error model/)).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});

test("EMP absolute tolerance endpoints show the derived width and survive submission", async ({ mount }) => {
  const component = await mount(<MsaGaugeDialogHarness legacy={false} method="emp" />);
  await component.getByText("EMP report settings", { exact: true }).click();
  await component.getByRole("spinbutton", { name: "Lower tolerance limit", exact: true }).fill("5");
  await component.getByRole("spinbutton", { name: "Upper tolerance limit", exact: true }).fill("25");
  await expect(component.getByText("Derived tolerance width: 20", { exact: true })).toBeVisible();
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  const settings = JSON.parse(await component.getByLabel("Submitted MSA").innerText());
  expect(settings.empReports.lowerTolerance).toBe(5);
  expect(settings.empReports.upperTolerance).toBe(25);
});

test("EMP linearity shows auxiliary samples, ANOVA and persists plot controls", async ({ mount, page }) => {
  await page.setViewportSize({width:460,height:1000});
  const component = await mount(<MsaViewHarness study="crossed" method="emp" advancedEmp dark />);
  await component.getByRole("button",{name:"EMP Linearity and Bias",exact:true}).click();
  await expect(component.getByText("Complete Standard pairs: 18",{exact:true})).toBeVisible();
  await expect(component.getByText("Auxiliary exclusions: 1",{exact:true})).toBeVisible();
  await expect(component.getByRole("rowheader",{name:"Regression",exact:true})).toBeVisible();
  await component.getByRole("checkbox",{name:"Linearity raw observations",exact:true}).uncheck();
  await expect(component.getByLabel("Saved chart preferences")).toContainText('"rawObservations":false');
  await component.getByRole("checkbox",{name:"Overall mean bias",exact:true}).check();
  await expect(component.getByLabel("Saved chart preferences")).toContainText('"overallMeanBias":true');
  expect(await page.evaluate(()=>document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});

test("EMP optional Standard survives model and dispersion edits", async ({ mount }) => {
  const component = await mount(<MsaGaugeDialogHarness legacy={false} method="emp" />);
  await component.getByRole("combobox",{name:"Known reference / standard",exact:true}).selectOption("Standard");
  await component.getByRole("combobox",{name:"Model Type",exact:true}).selectOption("main");
  await expect(component.getByRole("combobox",{name:"Known reference / standard",exact:true})).toHaveValue("Standard");
  await component.getByRole("combobox",{name:"Chart Dispersion Type",exact:true}).selectOption("standardDeviation");
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  expect(JSON.parse(await component.getByLabel("Submitted definition").innerText()).roles.reference.name).toBe("Standard");
});

test("EMP formal comparisons show decisions and preserve display choices", async ({ mount, page }) => {
  await page.setViewportSize({ width: 460, height: 1000 });
  const component = await mount(<MsaViewHarness study="crossed" method="emp" advancedEmp dark />);
  await component.getByRole("button", { name: "ANOM Bias Comparison", exact: true }).click();
  await expect(component.getByText("Operator-by-part interaction mean square", { exact: true })).toBeVisible();
  await expect(component.getByRole("cell", { name: "Above", exact: true })).toBeVisible();
  await component.getByRole("combobox", { name: "Comparison point style", exact: true }).selectOption("needles");
  await component.getByRole("checkbox", { name: "Decision-limit shading", exact: true }).check();
  await expect(component.getByLabel("Saved chart preferences")).toContainText('"style":"needles"');
  await expect(component.getByLabel("Saved chart preferences")).toContainText('"shading":true');
  await component.getByRole("button", { name: "ANOM Test-Retest Error Comparison", exact: true }).click();
  await expect(component.getByText("Deterministic joint-distribution calibration (65536 paths)", { exact: true })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});

test("EMP comparison alpha is an editable statistical input", async ({ mount }) => {
  const component = await mount(<MsaGaugeDialogHarness legacy={false} method="emp" />);
  await component.getByText("EMP report settings", { exact: true }).click();
  await component.getByRole("spinbutton", { name: "Comparison alpha", exact: true }).fill("0.01");
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  expect(JSON.parse(await component.getByLabel("Submitted MSA").innerText()).empReports.alpha).toBe(0.01);
});

test("EMP comparisons render translated decisions at narrow width", async ({ mount, page }) => {
  await page.setViewportSize({ width:460,height:900 });
  const component = await mount(<MsaViewHarness study="crossed" method="emp" advancedEmp locale="zh-CN" />);
  await component.getByRole("button", { name:"ANOM 偏倚比较",exact:true }).click();
  await expect(component.getByRole("cell", { name:"高于上限",exact:true })).toBeVisible();
  await expect(component.getByRole("combobox", { name:"比较点样式",exact:true })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});

test("EMP diagnostic display settings persist without changing the study", async ({ mount, page }) => {
  await page.setViewportSize({ width: 460, height: 1000 });
  const component = await mount(<MsaViewHarness study="crossed" method="emp" dark />);
  await component.getByRole("button", { name: "Diagnostics", exact: true }).click();
  await component.getByRole("button", { name: "Chart display", exact: true }).click();
  await component.getByRole("checkbox", { name: "Connect points", exact: true }).uncheck();
  await expect(component.getByLabel("Saved chart preferences")).toContainText('"connectPoints":false');
  await component.getByRole("checkbox", { name: "Raw observations", exact: true }).check();
  await expect(component.getByLabel("Saved chart preferences")).toContainText('"rawObservations":true');
  await expect(component.locator("canvas")).toHaveCount(2);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await component.unmount();
  const reopened = await mount(<MsaViewHarness study="crossed" method="emp" persisted={{
    section:"diagnostics",diagnostics:{connectPoints:false,rawObservations:true},
  }} />);
  await reopened.getByRole("button", { name: "Chart display", exact: true }).click();
  await expect(reopened.getByRole("checkbox", { name: "Connect points", exact: true })).not.toBeChecked();
  await expect(reopened.getByRole("checkbox", { name: "Raw observations", exact: true })).toBeChecked();
});

test("EMP advanced Gauge R&R and resolution reports persist display-only options", async ({ mount, page }) => {
  await page.setViewportSize({ width: 460, height: 1000 });
  const component = await mount(<MsaViewHarness study="crossed" method="emp" advancedEmp dark />);
  await component.getByRole("button", { name: "EMP Gauge R&R Results", exact: true }).click();
  await expect(component.getByText("Interactions excluded from EMP reproducibility: 2", { exact: true })).toBeVisible();
  await component.getByRole("button", { name: "AIAG Gauge R&R Results", exact: true }).click();
  await component.getByRole("checkbox", { name: "AIAG labels", exact: true }).check();
  await expect(component.getByRole("columnheader", { name: "AIAG label", exact: true })).toBeVisible();
  await expect(component.getByRole("cell", { name: "EV", exact: true })).toBeVisible();
  await component.getByRole("checkbox", { name: "Discrimination ratio", exact: true }).check();
  await expect(component.getByText("2.34521", { exact: true })).toBeVisible();
  await expect(component.getByLabel("Saved chart preferences")).toContainText('"aiagLabels":true');
  await expect(component.getByLabel("Saved chart preferences")).toContainText('"discriminationRatio":true');
  await component.getByRole("button", { name: "Effective Resolution", exact: true }).click();
  await expect(component.getByText("Smallest effective increment", { exact: true })).toBeVisible();
  await expect(component.getByText("0.148388", { exact: true })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});

test("EMP report settings preserve versioned options and clear them for another method", async ({ mount }) => {
  const component = await mount(<MsaGaugeDialogHarness legacy={false} method="emp" />);
  await component.getByText("EMP report settings", { exact: true }).click();
  await component.getByRole("spinbutton", { name: "Measurement increment (optional)", exact: true }).fill("0.05");
  await component.getByRole("checkbox", { name: "Include interactions in EMP reproducibility", exact: true }).check();
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  const settings = JSON.parse(await component.getByLabel("Submitted MSA").innerText());
  expect(settings.empReports).toEqual({
    schemaVersion: 1, alpha: 0.05, includeInteractionsInReproducibility: true,
    measurementIncrement: 0.05, lowerTolerance: null, upperTolerance: null,
  });
  await component.unmount();
  const edited = await mount(<MsaGaugeDialogHarness legacy={false} method="emp" empReports={settings.empReports} />);
  await edited.getByText("EMP report settings", { exact: true }).click();
  await expect(edited.getByRole("spinbutton", { name: "Measurement increment (optional)", exact: true })).toHaveValue("0.05");
  await edited.getByRole("combobox", { name: "MSA Method", exact: true }).selectOption("grr");
  await edited.getByRole("button", { name: "Apply", exact: true }).click();
  expect(JSON.parse(await edited.getByLabel("Submitted MSA").innerText()).empReports).toBeUndefined();
});

for(const width of [1100,460]) {
  test(`MSA shared report and finite graph at ${width}px`,async({mount,page})=>{
    await page.setViewportSize({width,height:900});
    const component=await mount(<MsaViewHarness />);
    await expect(component.getByText("Cgk",{exact:true})).toBeVisible();
    const canvas = component.getByRole("img",{name:"Measurement sequence",exact:true}).locator("canvas");
    await expect(canvas).toBeVisible();
    await expect(component.locator("[data-msa-report]")).toBeVisible();
    const overflow=await page.evaluate(()=>document.documentElement.scrollWidth>window.innerWidth);
    expect(overflow).toBe(false);
    const painted=await canvas.evaluate((node)=>{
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
test("MSA Chinese report uses translated metrics",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<MsaViewHarness locale="zh-CN" dark />);
  await expect(component.getByText("偏倚",{exact:true})).toBeVisible();
  const methods=component.getByRole("button",{name:"方法与假设",exact:true});
  await expect(methods).toHaveAttribute("aria-expanded","false");
  await expect(component.getByText(/样本标准差/)).toHaveCount(0);
  await methods.click();
  await expect(component.getByText(/样本标准差/)).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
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

test("Separate gauge launcher streamlines variable and attribute choices at narrow width", async ({ mount, page }) => {
  await page.setViewportSize({ width: 460, height: 1000 });
  const component = await mount(<MsaGaugeDialogHarness launcher="variabilityGauge" newStudy dark includeThird={false} />);
  await expect(component.getByRole("dialog", { name: "Variability / Attribute Gauge Study", exact: true })).toBeVisible();
  const study = component.getByRole("combobox", { name: "Study", exact: true });
  await expect(study.locator("option")).toHaveText(["Variability Gauge Study", "Attribute R&R (ARR)"]);
  await expect(study).toHaveValue("grr");
  await expect(component.getByRole("combobox", { name: "MSA Method", exact: true })).toHaveCount(0);
  const model = component.getByRole("combobox", { name: "Model Type", exact: true });
  await expect(model.locator("option")).toHaveCount(6);
  await expect(component.getByRole("combobox", { name: "Chart Dispersion Type", exact: true })).toHaveValue("range");
  await study.selectOption("attribute");
  await expect(model).toHaveCount(0);
  await expect(component.getByRole("combobox", { name: "Known reference / standard", exact: true })).toBeVisible();
  await expect(component.getByRole("combobox", { name: "Chart Dispersion Type", exact: true })).toHaveCount(0);
  await study.selectOption("grr");
  await expect(model).toHaveValue("crossed");
  await expect(component.getByRole("button", { name: "Other MSA studies", exact: true })).toHaveCount(0);
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(component.getByLabel("Submitted launcher")).toHaveText("variabilityGauge");
  const submitted = JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(submitted.settings.method).toBe("grr");
  expect(submitted.study).toBe("crossed");
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});

test("Separate attribute study interprets numeric ratings categorically", async ({ mount }) => {
  const component = await mount(<MsaGaugeDialogHarness launcher="variabilityGauge" newStudy includeThird={false} />);
  await component.getByRole("combobox", { name: "Study", exact: true }).selectOption("attribute");
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  const attribute = JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(attribute.study).toBe("attribute");
  expect(attribute.roles.response).toEqual({ name: "Measurement", type: "nominal" });
  expect(attribute.settings.method).toBeUndefined();
  await expect(component.getByLabel("Submitted launcher")).toHaveText("variabilityGauge");
});

test("Separate gauge launcher reopens with its own controls", async ({ mount }) => {
  const component = await mount(<MsaGaugeDialogHarness launcher="variabilityGauge" legacy={false} />);
  await expect(component.getByRole("dialog", { name: "Variability / Attribute Gauge Study", exact: true })).toBeVisible();
  await expect(component.getByRole("combobox", { name: "Study", exact: true })).toHaveValue("grr");
});

test("Separate gauge launcher accepts categorical-only attribute data", async ({ mount }) => {
  const component = await mount(<MsaAttributeDialogHarness launcher="variabilityGauge" />);
  await expect(component.getByRole("dialog", { name: "Variability / Attribute Gauge Study", exact: true })).toBeVisible();
  await expect(component.getByRole("combobox", { name: "Study", exact: true })).toHaveValue("attribute");
  await expect(component.getByRole("combobox", { name: "Measurement / rating", exact: true })).toHaveValue("Rating");
  await expect(component.getByRole("button", { name: "Apply", exact: true })).toBeEnabled();
});

test("MSA legacy gauge retains Range and explicitly adopts independent JMP chart selection",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<MsaGaugeDialogHarness />);
  await expect(component.getByRole("combobox",{name:"Chart Dispersion Type",exact:true})).toHaveValue("range");
  await component.getByRole("combobox",{name:"Chart Dispersion Type",exact:true}).selectOption("standardDeviation");
  await component.getByText("Analysis settings", { exact: true }).click();
  await expect(component.getByRole("combobox",{name:"Variance estimator",exact:true})).toHaveValue("reml");
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const settings=JSON.parse(await component.getByLabel("Submitted MSA").innerText());
  expect(settings.chartDispersionType).toBe("standardDeviation");
  expect(settings.estimator).toBe("reml");
  expect(settings.calculationMode).toBe("jmpMethodV1");
  expect(settings.method).toBe("grr");
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});

test("MSA unrelated legacy edits retain omitted workflow and chart-only estimator",async({mount})=>{
  const component=await mount(<MsaGaugeDialogHarness />);
  await component.getByText("Analysis settings", { exact: true }).click();
  await component.getByRole("spinbutton",{name:"Tolerance range (optional)",exact:true}).fill("25");
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const settings=JSON.parse(await component.getByLabel("Submitted MSA").innerText());
  expect(settings.calculationMode).toBeUndefined();
  expect(settings.chartDispersionType).toBeUndefined();
  expect(settings.estimator).toBe("reml");
  expect(settings.tolerance).toBe(25);
});

test("MSA matches JMP method, dispersion and six model choices independently",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<MsaGaugeDialogHarness legacy={false} />);
  const method=component.getByRole("combobox",{name:"MSA Method",exact:true});
  await expect(method.locator("option")).toHaveText(["EMP (Evaluating the Measurement Process)","Gauge R&R","Type 1 Gauge"]);
  const dispersion=component.getByRole("combobox",{name:"Chart Dispersion Type",exact:true});
  const model=component.getByRole("combobox",{name:"Model Type",exact:true});
  const estimator=component.getByRole("combobox",{name:"Variance estimator",exact:true});
  await expect(model.locator("option")).toHaveText(["Main","Crossed","Crossed with Two Factor Interactions","Nested","Crossed then Nested (3 Factors Only)","Nested then Crossed (3 Factors Only)"]);
  await expect(dispersion.locator("option")).toHaveText(["Range","Standard Deviation"]);
  expect(await component.getByRole("combobox").evaluateAll((els)=>els.slice(0,3).map((el)=>(el as HTMLSelectElement).value)))
    .toEqual(["grr","standardDeviation","crossed"]);
  await dispersion.selectOption("range");
  await expect(model).toBeVisible();
  await component.getByText("Analysis settings", { exact: true }).click();
  await expect(estimator).toHaveValue("reml");
  for(const name of ["main","crossed","twoFactorInteractions","nested"]){
    await model.selectOption(name);
    await expect(model).toHaveValue(name);
    await expect(dispersion).toHaveValue("range");
    await expect(component.getByRole("combobox",{name:"GR&R design",exact:true})).toHaveCount(0);
  }
  await model.selectOption("crossedThenNested");
  await expect(model.locator("option:checked")).toHaveText(/3 Factors Only/);
  await expect(component.getByRole("combobox",{name:"Third factor (C)",exact:true})).toBeVisible();
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeDisabled();
  await component.getByRole("combobox",{name:"Third factor (C)",exact:true}).selectOption("Third");
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeEnabled();
  await expect(estimator.locator("option")).toHaveCount(1);
  await model.selectOption("nestedThenCrossed");
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeEnabled();
  await dispersion.selectOption("standardDeviation");
  await expect(model).toHaveValue("nestedThenCrossed");
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const submitted=JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(submitted.study).toBe("expanded");
  expect(submitted.roles.third.name).toBe("Third");
  expect(submitted.settings.model).toBe("nestedThenCrossed");
});

test("MSA GRR Range remains a chart choice and Average-and-Range is an explicit estimator",async({mount})=>{
  const component=await mount(<MsaGaugeDialogHarness legacy={false} />);
  await component.getByRole("combobox",{name:"Chart Dispersion Type",exact:true}).selectOption("range");
  await component.getByText("Analysis settings", { exact: true }).click();
  await expect(component.getByRole("combobox", { name: "Variance estimator", exact: true })).toHaveValue("reml");
  await component.getByRole("combobox", { name: "Variance estimator", exact: true }).selectOption("averageRange");
  await component.getByRole("combobox", { name: "Chart Dispersion Type", exact: true }).selectOption("standardDeviation");
  await expect(component.getByRole("combobox", { name: "Variance estimator", exact: true })).toHaveValue("averageRange");
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const settings=JSON.parse(await component.getByLabel("Submitted MSA").innerText());
  expect(settings.estimator).toBe("averageRange");
  expect(settings.calculationMode).toBe("jmpMethodV1");
  expect(settings.method).toBe("grr");
});

test("MSA categories expose only applicable controls and EMS hides REML settings",async({mount})=>{
  const component=await mount(<MsaGaugeDialogHarness legacy={false} />);
  await component.getByText("Analysis settings", { exact: true }).click();
  const estimator=component.getByRole("combobox",{name:"Variance estimator",exact:true});
  await estimator.selectOption("ems");
  await expect(component.getByRole("spinbutton",{name:"REML maximum iterations",exact:true})).toHaveCount(0);
  await estimator.selectOption("reml");
  await expect(component.getByRole("spinbutton",{name:"REML maximum iterations",exact:true})).toBeVisible();
  await component.getByRole("button", { name: "Other MSA studies", exact: true }).click();
  const study=component.getByRole("combobox",{name:"Study",exact:true});
  await expect(study.locator("option")).toHaveText(["Attribute R&R (ARR)","Linearity Study","Stability Analysis","Destructive Testing MSA (Nested)"]);
  await study.selectOption("destructive");
  await expect(component.getByRole("combobox",{name:"Chart Dispersion Type",exact:true}).locator("option")).toHaveCount(1);
  await expect(component.getByRole("combobox",{name:"Model Type",exact:true})).toHaveValue("nested");
  for(const value of ["attribute","linearityBias","stability"]){
    await study.selectOption(value);
    for(const name of ["Chart Dispersion Type","Model Type","Variance estimator","GR&R design"]){
      await expect(component.getByRole("combobox",{name,exact:true})).toHaveCount(0);
    }
  }
  await component.getByRole("button", { name: "Back to MSA methods", exact: true }).click();
  await component.getByRole("combobox", { name: "MSA Method", exact: true }).selectOption("typeI");
  await expect(component.getByRole("spinbutton", { name: "Reference value", exact: true })).toBeVisible();
  await expect(component.getByRole("combobox", { name: "Model Type", exact: true })).toHaveCount(0);
});

test("MSA localized dark narrow workflow retains dependent selection and keyboard focus",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<MsaGaugeDialogHarness legacy={false} locale="zh-CN" dark />);
  await expect(component.getByRole("combobox",{name:"MSA 方法",exact:true}).locator("option")).toHaveCount(3);
  await component.getByRole("combobox",{name:"模型类型",exact:true}).selectOption("crossedThenNested");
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

test("MSA new launch defaults to EMP Range Crossed and submits a genuine method identity", async ({ mount }) => {
  const component = await mount(<MsaGaugeDialogHarness newStudy />);
  await expect(component.getByRole("combobox", { name: "MSA Method", exact: true })).toHaveValue("emp");
  await expect(component.getByRole("combobox", { name: "Chart Dispersion Type", exact: true })).toHaveValue("range");
  await expect(component.getByRole("combobox", { name: "Model Type", exact: true })).toHaveValue("crossed");
  await component.getByRole("combobox", { name: "Operator / rater (A)", exact: true }).selectOption("");
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  const submitted = JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(submitted.settings.method).toBe("emp");
  expect(submitted.settings.calculationMode).toBe("jmpMethodV1");
  expect(submitted.settings.estimator).toBe("auto");
  expect(submitted.roles.operator).toBeNull();
});

test("MSA EMP report distinguishes ICC classification and variance basis with core charts", async ({ mount, page }, testInfo) => {
  await page.setViewportSize({ width: 460, height: 1000 });
  const component = await mount(<MsaViewHarness method="emp" study="crossed" dark />);
  await expect(component.getByText("EMP Results", { exact: true })).toBeVisible();
  await expect(component.getByRole("rowheader", { name: "Test-Retest Error", exact: true })).toBeVisible();
  await expect(component.getByText(/Potential monitor.*First Class/)).toBeVisible();
  await expect(component.getByText(/Current monitor.*Second Class/)).toBeVisible();
  await expect(component.getByText("Calculation basis: variance components", { exact: true })).toBeVisible();
  await component.getByRole("button", { name: "Measurement pattern", exact: true }).click();
  await expect(component.getByRole("img", { name: "Parallelism plot", exact: true })).toBeVisible();
  await component.getByRole("button", { name: "Diagnostics", exact: true }).click();
  await expect(component.getByRole("img", { name: "Average chart", exact: true })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await page.screenshot({ path: testInfo.outputPath("emp-core-dark-narrow.png"), fullPage: true });
});

test("MSA Chinese SD dispersion report stays contained at narrow width",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<MsaViewHarness locale="zh-CN" dispersionType="standardDeviation" />);
  await component.getByRole("button",{name:"诊断",exact:true}).click();
  await component.getByRole("button",{name:"子组离散值",exact:true}).click();
  await expect(component.getByRole("img",{name:"标准差图",exact:true})).toBeVisible();
  await expect(component.getByText("至少需要两个有效测量值。",{exact:true})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});

test("nested MSA puts evidence and variance components before charts with correct ANOVA strata",async({mount})=>{
  const component=await mount(<MsaViewHarness study="destructive" nestedReport="balanced" />);
  const conclusion=component.getByRole("button",{name:"Engineering conclusion",exact:true});
  await expect(conclusion).toBeVisible();
  await expect(component.getByText("Reproducibility variance exceeds repeatability variance.",{exact:true})).toBeVisible();
  const evidence=component.getByRole("table",{name:"Conclusion evidence",exact:true});
  await expect(evidence.getByRole("row",{name:"Gauge R&R / study % 59.7614",exact:true})).toBeVisible();
  await expect(evidence.getByRole("row",{name:"Distinct categories (floor) 1",exact:true})).toBeVisible();
  await expect(evidence.getByRole("row",{name:"Gauge R&R / tolerance % 44.7214",exact:true})).toBeVisible();
  await expect(component.getByText("Nested parts differ between appraisers; these results do not identify a worst appraiser.",{exact:true})).toBeVisible();
  const variance=component.getByRole("table",{name:"Variation decomposition",exact:true});
  await expect(variance).toBeVisible();
  await expect(variance).toHaveCount(1);
  const charts=component.getByRole("group",{name:"Core charts",exact:true});
  expect((await conclusion.boundingBox())!.y).toBeLessThan((await variance.boundingBox())!.y);
  expect((await variance.boundingBox())!.y).toBeLessThan((await charts.boundingBox())!.y);
  const anova=component.getByRole("table",{name:"Classical nested ANOVA",exact:true});
  await expect(anova.getByRole("cell",{name:"37.5",exact:true})).toBeVisible();
  await expect(anova.getByRole("cell",{name:"16",exact:true})).toBeVisible();
  await expect(anova.getByRole("columnheader",{name:"Denominator DF",exact:true})).toBeVisible();
  await expect(component.getByText("Classical balanced-design tests; not tests of REML variance estimates.",{exact:true})).toBeVisible();
});

test("nested MSA explains unavailable ANOVA without hiding the variance estimates",async({mount})=>{
  const component=await mount(<MsaViewHarness study="destructive" nestedReport="unbalanced" />);
  await expect(component.getByText("Classical nested ANOVA requires equal repeats and equal part counts per appraiser.",{exact:true})).toBeVisible();
  await expect(component.getByRole("table",{name:"Variation decomposition",exact:true})).toBeVisible();
  await expect(component.getByRole("table",{name:"Classical nested ANOVA",exact:true})).toHaveCount(0);
  const conclusion=component.getByRole("button",{name:"Engineering conclusion",exact:true}).locator("..");
  await expect(conclusion.getByText(/Statistical significance unavailable:.*equal repeats/)).toBeVisible();
  await expect(conclusion.getByText(/not statistically significant/)).toHaveCount(0);
});

test("nested MSA explains classical significance separately from practical measurement importance",async({mount})=>{
  const component=await mount(<MsaViewHarness study="destructive" nestedReport="balanced" />);
  const conclusion=component.getByRole("button",{name:"Engineering conclusion",exact:true}).locator("..");
  await expect(conclusion.getByText("Operator: statistically significant (p = 0.00360223, α = 0.05).",{exact:true})).toBeVisible();
  await expect(conclusion.getByText("Part (operator): statistically significant (p = 0.00235702, α = 0.05).",{exact:true})).toBeVisible();
  await expect(conclusion.getByText(/35.7143% of total variance.*59.7614% of total study variation/)).toBeVisible();
  await expect(conclusion.getByText(/44.7214% of the specified tolerance width/)).toBeVisible();
  await expect(conclusion.getByText(/Statistical significance alone does not determine measurement suitability/)).toBeVisible();
  const decomposition=component.getByRole("button",{name:"Variation decomposition",exact:true}).locator("..");
  const methods=decomposition.getByRole("button",{name:"Method and assumptions",exact:true});
  await expect(methods).toHaveAttribute("aria-expanded","false");
  await expect(decomposition.getByText(/9% contribution corresponds to 30% study variation/)).toHaveCount(0);
  await methods.focus();await methods.press("Enter");
  await expect(decomposition.getByText(/component variance.*total variance.*100/)).toBeVisible();
  await expect(decomposition.getByText(/component standard deviation.*total standard deviation.*100/)).toBeVisible();
  await expect(decomposition.getByText(/9% contribution corresponds to 30% study variation/)).toBeVisible();
  await methods.click();await expect(methods).toHaveAttribute("aria-expanded","false");
});

test("nested MSA does not turn nonsignificance into equivalence or unavailable ratios into suitability",async({mount})=>{
  const component=await mount(<MsaViewHarness study="destructive" nestedReport="nonsignificant" missingTolerance />);
  const conclusion=component.getByRole("button",{name:"Engineering conclusion",exact:true}).locator("..");
  await expect(conclusion.getByText("Operator: not statistically significant (p = 0.00360223, α = 0.001).",{exact:true})).toBeVisible();
  await expect(conclusion.getByText(/does not demonstrate absence of variation or equivalence/)).toBeVisible();
  await expect(conclusion.getByText("Tolerance-based suitability is not assessed without a tolerance result.",{exact:true})).toBeVisible();
  await component.unmount();
  const empty=await mount(<MsaViewHarness study="destructive" nestedReport="noVariation" />);
  const emptyConclusion=empty.getByRole("button",{name:"Engineering conclusion",exact:true}).locator("..");
  await expect(emptyConclusion.getByText(/Relative measurement variation is unavailable/)).toBeVisible();
  await expect(emptyConclusion.getByText(/not statistically significant/)).toHaveCount(0);
});

test("nested MSA reports a zero ANOVA denominator explicitly",async({mount})=>{
  const component=await mount(<MsaViewHarness study="destructive" nestedReport="zero" />);
  await expect(component.getByText("The denominator mean square is zero; F and p are unavailable.",{exact:true})).toBeVisible();
  const conclusion=component.getByRole("button",{name:"Engineering conclusion",exact:true}).locator("..");
  await expect(conclusion.getByText(/Part \(operator\): statistical significance unavailable/)).toBeVisible();
});

test("nested MSA keeps missing tolerance and Chinese dark narrow results readable",async({mount,page},testInfo)=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<MsaViewHarness study="destructive" nestedReport="tiny" missingTolerance locale="zh-CN" dark />);
  const report=component.locator("[data-msa-nested]");
  await expect(report).toBeVisible();
  await expect(report.getByRole("table")).toHaveCount(3);
  await expect(report.getByText(/操作者：具有统计显著性/)).toBeVisible();
  const methods=report.locator("[data-analysis-block='methods']").getByRole("button");
  await expect(methods).toHaveAttribute("aria-expanded","false");
  await methods.click();
  await expect(report.getByText(/9% 的方差贡献对应 30% 的研究变差/)).toBeVisible();
  await expect(report.getByRole("cell",{name:"3.76008E-27",exact:true})).toBeVisible();
  const probability=report.getByRole("cell",{name:"0.00360223",exact:true});
  expect(await probability.evaluate((cell)=>{
    const range=document.createRange();range.selectNodeContents(cell);
    return range.getClientRects().length;
  })).toBe(1);
  expect(await probability.evaluate((cell)=>{
    const range=document.createRange();range.selectNodeContents(cell);
    const text=range.getBoundingClientRect(),bounds=cell.getBoundingClientRect();
    return text.left>=bounds.left && text.right<=bounds.right;
  })).toBe(true);
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
  await page.screenshot({path:testInfo.outputPath("nested-msa-zh-dark.png"),fullPage:true});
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
