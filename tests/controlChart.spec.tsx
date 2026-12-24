import { expect,test } from "@playwright/experimental-ct-react";
import { ControlChartHarness } from "./ControlChartHarness";

test("Signals and data groups observations by rule and expands only the selected rule", async ({ mount }) => {
  const component = await mount(<ControlChartHarness ruleHits={[
    { rule: "run9", start: 0, end: 8 }, { rule: "run9", start: 1, end: 9 },
    { rule: "trend6", start: 4, end: 9 },
  ]} />);
  const section = component.getByRole("region", { name: "Signals and data", exact: true });
  const table = section.getByRole("table", { name: "Rule evidence", exact: true });
  await expect(table.getByRole("row")).toHaveCount(3);
  await expect(table.getByRole("row").filter({ hasText: "9 points on one side" }).getByRole("cell")).toHaveText(["9, 10", "2"]);
  await expect(table.getByRole("row").filter({ hasText: "6 points increasing or decreasing" }).getByRole("cell")).toHaveText(["10", "1"]);
  await expect(section.getByRole("combobox")).toHaveCount(0);
  await expect(component.getByRole("button", { name: "Signal investigation and interpretation", exact: true })).toHaveCount(0);
  await expect(section.getByRole("button", { name: "Chart data", exact: true })).toHaveCount(0);
  const run = table.getByRole("button", { name: /^9 points on one side/ });
  const trend = table.getByRole("button", { name: /^6 points increasing or decreasing/ });
  await run.click();
  await section.getByRole("combobox").selectOption("9");
  await expect(section.getByRole("table", { name: /Original rule window/ })).toHaveCount(1);
  await expect(section.getByRole("table", { name: /Original rule window/ })).toContainText("9");
  await trend.click();
  await expect(run).toHaveAttribute("aria-expanded", "false");
  await expect(trend).toHaveAttribute("aria-expanded", "true");
  await expect(section.getByText("lot-from-source", { exact: true })).toHaveCount(0);
  await expect(section.getByRole("combobox")).toHaveCount(1);
  await section.getByRole("combobox").selectOption("9");
  await expect(section.getByRole("table", { name: /Original rule window/ })).toHaveCount(1);
  await expect(section.getByRole("table", { name: /Original rule window: 6 points/ })).toBeVisible();
});

test("compact rule groups bound observation previews without losing the full count", async ({ mount }) => {
  const component = await mount(<ControlChartHarness ruleHits={
    Array.from({ length: 35 }, (_, index) => ({ rule: "beyond3" as const, start: index, end: index }))
  } />);
  const table = component.getByRole("table", { name: "Rule evidence", exact: true });
  const row = table.getByRole("row").filter({ hasText: "1 point beyond 3σ" });
  await expect(row.getByRole("cell").last()).toHaveText("35");
  await expect(row).toContainText("(first 30)");
  await expect(row.getByRole("cell").first()).not.toContainText("31");
  await row.getByRole("button").click();
  await component.getByRole("button", { name: "Show more episodes", exact: true }).click();
  await expect(component.getByRole("combobox", { name: "Inspect observation: 1 point beyond 3σ, 35–35", exact: true })).toBeVisible();
});

test("rule groups keep Moving Range endpoints numbered from the second observation", async ({ mount }) => {
  const component = await mount(<ControlChartHarness ruleHits={[{ rule: "beyond3", start: 2, end: 2 }]}
    movingRangeHits={[{ rule: "beyond3", start: 1, end: 1 }]} />);
  const table = component.getByRole("table", { name: "Rule evidence", exact: true });
  await expect(table.getByRole("row")).toHaveCount(3);
  await expect(table.getByRole("row").filter({ hasText: "1 point beyond 3σ" }).getByRole("cell")).toHaveText(["3", "1"]);
  const movingRange = table.getByRole("row").filter({ hasText: "Moving Range" });
  await expect(movingRange.getByRole("cell")).toHaveText(["3", "1"]);
  await movingRange.getByRole("button").click();
  await component.getByRole("combobox").selectOption("1");
  await expect(component.getByRole("table", { name: /Original rule window/ }).getByRole("rowheader")).toHaveText(["3"]);
});

test("switching rule groups cancels pending source inspection", async ({ mount, page }) => {
  const component = await mount(<ControlChartHarness inspectionDelay={600} ruleHits={[
    { rule: "run9", start: 0, end: 8 }, { rule: "trend6", start: 3, end: 8 },
  ]} />);
  const table = component.getByRole("table", { name: "Rule evidence", exact: true });
  await table.getByRole("button", { name: /^9 points on one side/ }).click();
  await component.getByRole("combobox").selectOption("8");
  await table.getByRole("button", { name: /^6 points increasing or decreasing/ }).click();
  await page.waitForTimeout(800);
  await expect(component.getByText("lot-from-source", { exact: true })).toHaveCount(0);
  await expect(component.getByRole("table", { name: /Original rule window/ })).toHaveCount(0);
  await component.getByRole("combobox").selectOption("8");
  await expect(component.getByText("lot-from-source", { exact: true })).toBeVisible();
});

test("NP presents validated subgroup totals and configuration before its chart", async ({ mount }) => {
  const component = await mount(<ControlChartHarness chartType="np" />);
  const summary = component.getByRole("region", { name: "Statistical summary", exact: true });
  await expect(summary).toContainText("Total inspected");
  await expect(summary).toContainText("400");
  await expect(summary).toContainText("Total defective");
  await expect(summary).toContainText("106");
  await expect(summary).toContainText("0.265");
  await expect(component.getByRole("region", { name: "Input configuration", exact: true })).toContainText("100");
  await expect(component.getByText(/Positive integer inspected sizes; counts are integers within 0…n/)).toBeVisible();
  await expect(component.getByText(/Independent units and a common nonconforming probability require engineering review/)).toBeVisible();
  expect(await summary.evaluate((node) => !!(node.compareDocumentPosition(
    document.querySelector(".analysis-msa-chart")!) & Node.DOCUMENT_POSITION_FOLLOWING))).toBe(true);
});

test("P shows variable inspected sizes without treating first-point limits as universal", async ({ mount }) => {
  const component = await mount(<ControlChartHarness chartType="p" attributeSampleSizes={[100, 200, 300, 400]} />);
  const summary = component.getByRole("region", { name: "Statistical summary", exact: true });
  await expect(summary).toContainText("1,000");
  await expect(summary).toContainText("0.106");
  await expect(summary).toContainText("100–400");
  await expect(summary).toContainText("Varies by point");
  await expect(component.getByText(/Variable n is allowed for P/)).toBeVisible();
});

test("no-signal evidence starts collapsed without hiding the summary or assumptions needing review", async ({ mount }) => {
  const component = await mount(<ControlChartHarness chartType="np" ruleHits={[]} />);
  await expect(component.getByRole("button", { name: "Rule evidence", exact: true })).toHaveAttribute("aria-expanded", "false");
  await expect(component.getByRole("region", { name: "Statistical summary", exact: true })).toContainText("No signals detected");
  await expect(component.getByText(/Independent units and a common nonconforming probability require engineering review/)).toBeVisible();
  await component.getByRole("button", { name: "Rule evidence", exact: true }).click();
  await expect(component.getByText("No rule signals detected.", { exact: true })).toBeVisible();
});

test("NP inspection discloses actual observation thresholds and original signal windows", async ({ mount }) => {
  const component = await mount(<ControlChartHarness chartType="np" />);
  await component.getByRole("button", { name: /Number Nonconforming.*Point beyond chart limits/ }).click();
  await component.getByRole("combobox", { name: /Inspect observation/ }).selectOption("3");
  await expect(component.getByText("Observed value: 100", { exact: true })).toBeVisible();
  await expect(component.getByText("Threshold: Strictly outside this point's limits [0, 5]", { exact: true })).toBeVisible();
  await expect(component.getByRole("table", { name: /Original rule window/ })).toContainText("4");
});

for (const scenario of ["disabled", "unavailable", "too short"] as const) {
  test(`${scenario} signal tests do not imply an evaluated no-signal result`, async ({ mount }) => {
    const component = await mount(<ControlChartHarness chartType={scenario === "disabled" ? "run" : "np"} ruleHits={[]}
      ruleCriteria={scenario === "disabled" ? [] : [{
        rule: "trend6", basis: "standardized", windowLength: 6, lower: null, upper: null, available: scenario === "too short",
      }]} />);
    const summary = component.getByRole("region", { name: "Statistical summary", exact: true });
    await expect(summary).toContainText("Signal tests were not evaluated");
    await expect(summary).not.toContainText("No signals detected");
    await component.getByRole("button", { name: "Rule evidence", exact: true }).click();
    await expect(component.getByText("No rule signals detected.", { exact: true })).toHaveCount(0);
  });
}

test("Edit Inputs excludes automatic inspection columns and preserves additional selections", async ({ mount }) => {
  const component = await mount(<ControlChartHarness mode="edit" chartType="xbarR" metadata={[
    { name: "Measurement", type: "continuous" }, { name: "Group", type: "nominal" },
    { name: "Order", type: "continuous" }, { name: "Inspected", type: "continuous" },
  ]} />);
  const metadata = component.getByRole("region", { name: "Additional inspection columns (optional, up to 6)", exact: true });
  await expect(metadata.getByRole("checkbox", { name: "Measurement", exact: true })).toHaveCount(0);
  await expect(metadata.getByRole("checkbox", { name: "Group", exact: true })).toHaveCount(0);
  await expect(metadata.getByRole("checkbox", { name: "Order", exact: true })).toBeChecked();
  await component.getByRole("combobox", { name: "Order column (optional)", exact: true }).selectOption("Order");
  await expect(metadata.getByRole("checkbox", { name: "Order", exact: true })).toHaveCount(0);
  await expect(metadata.getByRole("checkbox", { name: "Inspected", exact: true })).toBeChecked();
  const display = component.getByRole("region", { name: "Display options", exact: true });
  await expect(metadata.getByRole("checkbox", { name: "Show slider navigators", exact: true })).toHaveCount(0);
  await display.getByRole("checkbox", { name: "Show slider navigators", exact: true }).check();
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  const definition = JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(definition.spc.metadata).toEqual([{ name: "Inspected", type: "continuous" }]);
  expect(definition.spc.showNavigator).toBe(true);
  expect(definition.response.name).toBe("Measurement");
  expect(definition.subgroup.name).toBe("Group");
  expect(definition.order.name).toBe("Order");
});

test("Edit Inputs collapses method conventions without hiding operational guidance", async ({ mount }) => {
  const component = await mount(<ControlChartHarness mode="edit" chartType="xbarR" />);
  const methods = component.getByRole("button", { name: "Method and assumptions", exact: true });
  await expect(methods).toHaveAttribute("aria-expanded", "false");
  const methodsFrame = methods.locator("..");
  expect(await methodsFrame.evaluate((frame) => {
    const title = frame.firstElementChild;
    return !!title && frame.clientHeight >= title.getBoundingClientRect().height;
  })).toBe(true);
  await expect(component.getByText(/Each matching window flags its endpoint/)).not.toBeVisible();
  await expect(component.getByText(/More rules increase false alarms/)).toBeVisible();
  await expect(component.getByText(/Use contiguous, equal-sized subgroups/)).toBeVisible();
  await expect(component.getByText(/Missing or non-finite role values/)).toBeVisible();
  await methods.focus();
  await methods.press("Enter");
  await expect(component.getByText(/Each matching window flags its endpoint/)).toBeVisible();
  expect(await methodsFrame.evaluate((frame) => Array.from(frame.children).every(
    (child) => child.getBoundingClientRect().bottom <= frame.getBoundingClientRect().bottom,
  ))).toBe(true);
  await methods.press("Space");
  await expect(methods).toHaveAttribute("aria-expanded", "false");
  await component.getByRole("button", { name: "Cancel", exact: true }).click();
  await expect(component.getByLabel("Submitted definition")).toHaveText("cancelled");
});

test("Edit Inputs localized narrow dark layout separates inspection and display", async ({ mount, page }) => {
  await page.setViewportSize({ width: 460, height: 900 });
  const component = await mount(<ControlChartHarness mode="edit" chartType="xbarR" locale="zh-CN" dark />);
  await expect(component.getByRole("region", { name: "附加检查列（可选，最多6列）", exact: true })).toBeVisible();
  await expect(component.getByRole("region", { name: "显示选项", exact: true })).toBeVisible();
  await expect(component.getByRole("button", { name: "方法与假设", exact: true })).toHaveAttribute("aria-expanded", "false");
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});

test("Xbar rules are opt-in and chart changes explain restricted eligibility", async ({ mount }) => {
  const component = await mount(<ControlChartHarness mode="edit" chartType="xbarR" />);
  const preset = component.getByRole("combobox", { name: "Signal rules", exact: true });
  await expect(preset).toHaveValue("basic");
  await preset.selectOption("westernElectric");
  await expect(component.getByRole("checkbox", { name: "8 points on one side", exact: true })).toBeChecked();
  await expect(component.getByRole("checkbox", { name: "9 points on one side", exact: true })).not.toBeChecked();
  await preset.selectOption("nelson");
  await expect(component.getByRole("checkbox", { name: "9 points on one side", exact: true })).toBeChecked();
  await expect(component.getByText(/Range and S panels/)).toBeVisible();
  await component.getByRole("combobox", { name: "Chart type", exact: true }).selectOption("p");
  await expect(component.getByRole("status").filter({ hasText: /Unsupported rules/ })).toBeVisible();
  await expect(component.getByRole("checkbox", { name: "9 points on one side", exact: true })).toBeDisabled();
  await expect(component.getByRole("checkbox", { name: "6 points increasing or decreasing", exact: true })).toBeChecked();
  await preset.selectOption("westernElectric");
  await expect(preset).toHaveValue("westernElectric");
  await expect(component.getByRole("checkbox", { name: "6 points increasing or decreasing", exact: true })).not.toBeChecked();
  await preset.selectOption("nelson");
  await component.getByRole("button", { name: "Apply", exact: true }).click();
  const definition = JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(definition.spc.rules).toEqual(["beyond3", "trend6", "alternating14"]);
  expect(definition).not.toHaveProperty("imr");
});

test("Xbar signal episodes inspect bounded subgroup pages and retain collapsed methods", async ({ mount }) => {
  const component = await mount(<ControlChartHarness chartType="xbarS" subgroupRows={30} />);
  await expect(component.getByRole("button", { name: "Input configuration", exact: true })).toBeVisible();
  await expect(component.getByRole("columnheader", { name: "Signals detected", exact: true })).toBeVisible();
  await component.getByRole("button", { name: /X-bar.*1 point beyond 3σ/ }).click();
  await component.getByRole("combobox", { name: /Inspect observation/ }).selectOption("3");
  await expect(component.getByText("Source rows 1–25 of 30 · plotted label: Batch 4", { exact: true })).toBeVisible();
  await component.getByRole("button", { name: "Next source rows", exact: true }).click();
  await expect(component.getByText("Source rows 26–30 of 30 · plotted label: Batch 4", { exact: true })).toBeVisible();
  await expect(component.getByRole("button", { name: "Previous source rows", exact: true })).toBeEnabled();
  await expect(component.getByRole("button", { name: "Next source rows", exact: true })).toBeDisabled();
  await expect(component.getByRole("button", { name: "Method and assumptions", exact: true })).toHaveAttribute("aria-expanded", "false");
});

test("Xbar delayed subgroup metadata is hidden after generation changes", async ({ mount, page }) => {
  const component = await mount(<ControlChartHarness chartType="xbarS" subgroupRows={30} inspectionDelay={800} />);
  await component.getByRole("button", { name: /X-bar.*1 point beyond 3σ/ }).click();
  await component.getByRole("combobox", { name: /Inspect observation/ }).selectOption("3");
  await component.update(<ControlChartHarness chartType="xbarS" subgroupRows={30} inspectionDelay={800} generation={1} />);
  await page.waitForTimeout(1000);
  await expect(component.getByText("lot-from-source", { exact: true })).not.toBeVisible();
});

for (const chartType of ["p", "np", "c", "u", "run", "ewma", "cusum"] as const) {
  test(`${chartType} shares the signal summary without inventing normal-zone controls`, async ({ mount }) => {
    const component = await mount(<ControlChartHarness chartType={chartType} />);
    await expect(component.getByRole("button", { name: "Input configuration", exact: true })).toBeVisible();
    await expect(component.getByRole("region", { name: "Signals and data", exact: true })).toBeVisible();
    if (chartType === "run") {
      await expect(component.getByRole("button", { name: "Rule evidence", exact: true })).toHaveAttribute("aria-expanded", "false");
      await expect(component.getByRole("region", { name: "Statistical summary", exact: true })).toContainText("Signal tests were not evaluated");
    } else {
      await expect(component.getByRole("columnheader", { name: "Signals detected", exact: true })).toBeVisible();
    }
    await expect(component.getByRole("button", { name: "Method and assumptions", exact: true })).toHaveAttribute("aria-expanded", "false");
    if (chartType === "ewma" || chartType === "cusum") {
      await expect(component.getByRole("table", { name: "Rule evidence", exact: true }).getByRole("row"))
        .toHaveCount(chartType === "cusum" ? 3 : 2);
      await component.getByRole("button", { name: new RegExp("Point beyond chart limits") }).first().click();
      await expect(component.getByRole("combobox", { name: /Inspect observation/ }).first()).toBeVisible();
    }
  });
}

test("Xbar localized narrow dark results keep charts and grouped evidence inside the page", async ({ mount, page }) => {
  await page.setViewportSize({ width: 460, height: 900 });
  const component = await mount(<ControlChartHarness chartType="xbarR" locale="zh-CN" dark />);
  await expect(component.locator("canvas")).toHaveCount(2);
  await expect(component.getByRole("button", { name: "方法与假设", exact: true })).toHaveAttribute("aria-expanded", "false");
  await component.getByRole("button", { name: /均值.*3σ/ }).click();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});

test("method notes start collapsed after results without hiding baseline warnings",async({mount})=>{
  const component=await mount(<ControlChartHarness />);
  const methods=component.getByRole("button",{name:"Method and assumptions",exact:true});
  await expect(methods).toHaveAttribute("aria-expanded","false");
  await expect(component.locator("[data-control-chart-report] > section").last().getByRole("button").first()).toHaveText(/Method and assumptions/);
  await expect(component.getByRole("status").filter({hasText:/20/})).toBeVisible();
  await expect(component.getByRole("img",{name:"Individuals",exact:true})).toBeVisible();
  await methods.focus();
  await methods.press("Enter");
  await expect(methods).toHaveAttribute("aria-expanded","true");
  await expect(component.getByText(/Phase I/).first()).toBeVisible();
  await methods.press("Space");
  await expect(methods).toHaveAttribute("aria-expanded","false");
  await expect(component.getByRole("status").filter({hasText:/20/})).toBeVisible();
});

test("chart-menu launch preselects subgroup roles without applying",async({mount})=>{
  const component=await mount(<ControlChartHarness mode="dialog" initialChartType="xbarS" />);
  await expect(component.getByRole("combobox",{name:"Chart type",exact:true})).toHaveValue("xbarS");
  await expect(component.getByRole("combobox",{name:"Subgroup ID",exact:true})).toBeVisible();
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeDisabled();
  await expect(component.getByLabel("Submitted definition")).toBeEmpty();
});

test("chart-menu EWMA launch requires historical inputs",async({mount})=>{
  const component=await mount(<ControlChartHarness mode="dialog" initialChartType="ewma" />);
  await expect(component.getByRole("combobox",{name:"Chart type",exact:true})).toHaveValue("ewma");
  await expect(component.getByRole("spinbutton",{name:"Historical target mean",exact:true})).toHaveValue("");
  await expect(component.getByRole("spinbutton",{name:"Historical process sigma",exact:true})).toHaveValue("");
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeDisabled();
});

test("saved analysis takes precedence over a menu launch default",async({mount})=>{
  const component=await mount(<ControlChartHarness mode="edit" chartType="cusum" initialChartType="ewma" />);
  await expect(component.getByRole("combobox",{name:"Chart type",exact:true})).toHaveValue("cusum");
  await expect(component.getByRole("spinbutton",{name:"Historical target mean",exact:true})).toHaveValue("325");
});

test("chart selector exposes the correct roles and all ten choices",async({mount})=>{
  const component=await mount(<ControlChartHarness mode="dialog" />);
  const type=component.getByRole("combobox",{name:"Chart type",exact:true});
  await expect(type.locator("option")).toHaveCount(10);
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
  await expect(component.getByRole("spinbutton",{name:"Historical target mean",exact:true})).toHaveCount(0);
  await type.selectOption("c");
  await expect(component.getByRole("combobox",{name:"Sample size / opportunity column",exact:true})).toHaveCount(0);
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const submitted=JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(submitted.chartType).toBe("c");
  expect(submitted.subgroup).toBeNull();
  expect(submitted.sampleSizeColumn).toBeNull();
});

test("EWMA requires explicit historical values and validates method parameters",async({mount})=>{
  const component=await mount(<ControlChartHarness mode="dialog" />);
  const type=component.getByRole("combobox",{name:"Chart type",exact:true});
  await type.selectOption("xbarR");
  await component.getByRole("combobox",{name:"Subgroup ID",exact:true}).selectOption("Group");
  await component.getByRole("combobox",{name:"Order column (optional)",exact:true}).selectOption("Order");
  await type.selectOption("ewma");
  await expect(component.getByRole("combobox",{name:"Subgroup ID",exact:true})).toHaveCount(0);
  const target=component.getByRole("spinbutton",{name:"Historical target mean",exact:true});
  const sigma=component.getByRole("spinbutton",{name:"Historical process sigma",exact:true});
  const lambda=component.getByRole("spinbutton",{name:"EWMA weight (lambda)",exact:true});
  const apply=component.getByRole("button",{name:"Apply",exact:true});
  await expect(target).toHaveValue("");
  await expect(sigma).toHaveValue("");
  await expect(apply).toBeDisabled();
  await target.fill("50");
  await sigma.fill("0");
  await expect(apply).toBeDisabled();
  await sigma.fill("2.0539");
  await lambda.fill("1.01");
  await expect(apply).toBeDisabled();
  await lambda.fill("0.3");
  await component.getByRole("spinbutton",{name:"EWMA limit multiplier (L)",exact:true}).fill("");
  await expect(apply).toBeDisabled();
  await component.getByRole("spinbutton",{name:"EWMA limit multiplier (L)",exact:true}).fill("3");
  await apply.click();
  const definition=JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(definition.memory).toEqual({method:"ewma",targetMean:50,sigma:2.0539,lambda:0.3,limitMultiplier:3});
  expect(definition.subgroup).toBeNull();
  expect(definition.order.name).toBe("Order");
});

test("switching memory methods retains the baseline but removes irrelevant settings",async({mount})=>{
  const component=await mount(<ControlChartHarness mode="edit" chartType="ewma" />);
  const type=component.getByRole("combobox",{name:"Chart type",exact:true});
  await expect(type).toBeFocused();
  await type.selectOption("cusum");
  await expect(component.getByRole("spinbutton",{name:"Historical target mean",exact:true})).toHaveValue("50");
  await expect(component.getByRole("spinbutton",{name:"Historical process sigma",exact:true})).toHaveValue("2.0539");
  await expect(component.getByRole("spinbutton",{name:"EWMA weight (lambda)",exact:true})).toHaveCount(0);
  const reference=component.getByRole("spinbutton",{name:"CUSUM reference value (k, sigma units)",exact:true});
  await reference.fill("0");
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeDisabled();
  await reference.fill("0.75");
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const definition=JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(definition.memory).toEqual({method:"cusum",targetMean:50,sigma:2.0539,referenceValue:0.75,decisionInterval:5});
});

test("CUSUM Edit Inputs retains settings and switching to a core chart clears them",async({mount})=>{
  const component=await mount(<ControlChartHarness mode="edit" chartType="cusum" />);
  await expect(component.getByRole("spinbutton",{name:"Historical target mean",exact:true})).toHaveValue("325");
  await expect(component.getByRole("spinbutton",{name:"CUSUM decision interval (h, sigma units)",exact:true})).toHaveValue("6.6077");
  await component.getByRole("combobox",{name:"Chart type",exact:true}).selectOption("imr");
  await expect(component.getByRole("spinbutton",{name:"Historical target mean",exact:true})).toHaveCount(0);
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  expect(JSON.parse(await component.getByLabel("Submitted definition").innerText())).not.toHaveProperty("memory");
});

test("I-MR presets, context and specifications persist without altering other chart inputs",async({mount})=>{
  const component=await mount(<ControlChartHarness mode="dialog" />);
  await expect(component.getByRole("checkbox",{name:"1 point beyond 3σ",exact:true})).toBeChecked();
  await expect(component.getByRole("checkbox",{name:"9 points on one side",exact:true})).not.toBeChecked();
  await expect(component.getByRole("checkbox",{name:"Show slider navigators",exact:true})).not.toBeChecked();
  await component.getByRole("combobox",{name:"Signal rules",exact:true}).selectOption("nelson");
  await expect(component.getByRole("checkbox",{name:"9 points on one side",exact:true})).toBeChecked();
  await expect(component.getByRole("checkbox",{name:"8 points on one side",exact:true})).not.toBeChecked();
  await component.getByRole("textbox",{name:"Units",exact:true}).fill("mm");
  await component.getByRole("spinbutton",{name:"LSL (specification)",exact:true}).fill("20");
  await component.getByRole("spinbutton",{name:"USL (specification)",exact:true}).fill("10");
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeDisabled();
  await component.getByRole("spinbutton",{name:"USL (specification)",exact:true}).fill("30");
  await component.getByRole("checkbox",{name:"Group",exact:true}).check();
  await component.getByRole("button",{name:"Apply",exact:true}).click();
  const definition=JSON.parse(await component.getByLabel("Submitted definition").innerText());
  expect(definition.imr.rules).toHaveLength(8);
  expect(definition.imr).toMatchObject({units:"mm",lsl:20,usl:30,metadata:[{name:"Group",type:"nominal"}]});
  expect(definition).not.toHaveProperty("memory");
});

test("I-MR point inspection accepts native object ordering and displays real metadata",async({mount})=>{
  const component=await mount(<ControlChartHarness />);
  await expect(component.getByText(/Individuals flagged endpoints: 1/)).toBeVisible();
  await component.getByRole("button",{name:/^1 point beyond 3σ/}).click();
  await component.getByRole("combobox",{name:/Inspect observation/}).selectOption("3");
  await expect(component.getByText("lot-from-source",{exact:true})).toBeVisible();
  await expect(component.getByText("Timestamp",{exact:true})).toBeVisible();
  await expect(component.getByRole("alert")).toHaveCount(0);
});

test("I-MR delayed point metadata is masked after the source generation changes",async({mount,page})=>{
  const component=await mount(<ControlChartHarness inspectionDelay={800} />);
  await component.getByRole("button",{name:/^1 point beyond 3σ/}).click();
  await component.getByRole("combobox",{name:/Inspect observation/}).selectOption("3");
  await component.update(<ControlChartHarness inspectionDelay={800} generation={1} />);
  await expect(component.getByText(/Individuals flagged endpoints: 1/)).toBeVisible();
  await page.waitForTimeout(1000);
  await expect(component.getByText("lot-from-source",{exact:true})).not.toBeVisible({timeout:1500});
});

test("I-MR investigation and shared legend preserve the observation zoom",async({mount})=>{
  const component=await mount(<ControlChartHarness inspectionDelay={1000} zoomProbe />);
  await expect(component.locator("canvas")).toHaveCount(2);
  const readZoom=component.getByRole("button",{name:"Read chart zoom",exact:true});
  const expected="[[{\"start\":20,\"end\":80}],[{\"start\":20,\"end\":80}]]";
  await component.getByRole("button",{name:"Zoom charts",exact:true}).click();
  await readZoom.click();
  await expect(component.getByLabel("Chart zoom")).toHaveText(expected);
  await component.getByRole("button",{name:/^1 point beyond 3σ/}).click();
  await component.getByRole("combobox",{name:/Inspect observation/}).selectOption("3");
  await readZoom.click();
  await expect(component.getByLabel("Chart zoom")).toHaveText(expected);
  await expect(component.getByText("lot-from-source",{exact:true})).toBeVisible();
  await readZoom.click();
  await expect(component.getByLabel("Chart zoom")).toHaveText(expected);
  await component.getByRole("button",{name:"Toggle centerline",exact:true}).click();
  await readZoom.click();
  await expect(component.getByLabel("Chart zoom")).toHaveText(expected);
});

test("I-MR groups all rules into compact episodes and inspects each flagged observation",async({mount})=>{
  const component=await mount(<ControlChartHarness ruleHits={[
    ...Array.from({length:35},(_,i)=>({rule:"beyond3" as const,start:i,end:i})),
    {rule:"run9",start:0,end:8},{rule:"run9",start:1,end:9},
    {rule:"trend6",start:30,end:35},
  ]} />);
  const run=component.getByRole("button",{name:"9 points on one side · Hits 2 · Episodes 1",exact:true});
  await expect(run).toHaveAttribute("aria-expanded","false");
  await expect(component.getByRole("combobox",{name:/Inspect observation/})).toHaveCount(0);
  await expect(component.getByRole("button",{name:/^6 points increasing or decreasing/})).toBeVisible();
  await run.click();
  await expect(component.getByRole("rowheader",{name:"1–10",exact:true})).toBeVisible();
  const inspect=component.getByRole("combobox",{name:"Inspect observation: 9 points on one side, 1–10",exact:true});
  await expect(inspect.locator("option")).toHaveText(["Inspect (2)","9","10"]);
  await inspect.selectOption({value:"9"});
  await expect(component.getByText("Individuals · Observation order: 10 · Value: 10",{exact:true})).toBeVisible();
  await expect(component.getByRole("row",{name:"10 Source row 10",exact:true})).toBeVisible();
  await inspect.selectOption({value:"8"});
  await expect(component.getByRole("row",{name:"9 Source row 9",exact:true})).toBeVisible();
  await component.getByRole("button",{name:/^1 point beyond 3σ/}).click();
  const laterPoint=component.getByRole("combobox",{name:"Inspect observation: 1 point beyond 3σ, 35–35",exact:true});
  await expect(laterPoint).toHaveCount(0);
  await component.getByRole("button",{name:"Show more episodes",exact:true}).click();
  await laterPoint.selectOption({value:"34"});
  await expect(component.getByRole("row",{name:"35 Source row 35",exact:true})).toBeVisible();
});

test("grouped rule evidence stays contained in a narrow localized dark report",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<ControlChartHarness locale="zh-CN" dark ruleHits={[
    {rule:"run9",start:0,end:8},{rule:"run9",start:1,end:9},
  ]} />);
  await component.getByRole("button",{name:/^连续 9 点位于同侧/}).click();
  await expect(component.getByRole("combobox")).toHaveCount(1);
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});

test("episode inspection can retry the same observation after a source read fails",async({mount})=>{
  const component=await mount(<ControlChartHarness inspectionFailOnce />);
  await component.getByRole("button",{name:/^1 point beyond 3σ/}).click();
  const inspect=component.getByRole("combobox",{name:/Inspect observation/});
  await inspect.selectOption("3");
  await expect(component.getByRole("alert")).toContainText("Inspection temporarily unavailable");
  await expect(inspect).toHaveValue("");
  await inspect.selectOption("3");
  await expect(component.getByText("lot-from-source",{exact:true})).toBeVisible();
  await expect(component.getByRole("alert")).toHaveCount(0);
});

test("long merged episodes reveal flagged observations progressively without losing later endpoints",async({mount})=>{
  const component=await mount(<ControlChartHarness ruleHits={
    Array.from({length:35},(_,i)=>({rule:"run9" as const,start:i,end:i+8}))
  } />);
  await component.getByRole("button",{name:/^9 points on one side/}).click();
  const inspect=component.getByRole("combobox",{name:/Inspect observation/});
  await expect(inspect.locator("option")).toHaveCount(31);
  await component.getByRole("button",{name:"More observations",exact:true}).click();
  await expect(inspect.locator("option")).toHaveCount(36);
  await inspect.selectOption({value:"42"});
  await expect(component.getByRole("row",{name:"43 Source row 43",exact:true})).toBeVisible();
});

for(const chartType of ["ewma","cusum"] as const) test(`${chartType} reports historical parameters and paints contained graphs`,async({mount,page})=>{
  await page.setViewportSize({width:chartType==="ewma"?1100:460,height:900});
  const component=await mount(<ControlChartHarness chartType={chartType} dark={chartType==="cusum"} />);
  await expect(component.getByText("Fixed historical baseline",{exact:true})).toBeVisible();
  const methods=component.getByRole("button",{name:"Method and assumptions",exact:true});
  await expect(methods).toHaveAttribute("aria-expanded","false");
  await expect(component.getByText(/never estimates them from these observations/)).toHaveCount(0);
  await methods.click();
  await expect(component.getByText(/never estimates them from these observations/)).toBeVisible();
  await expect(component.getByText(/Phase I estimates/)).toHaveCount(0);
  await expect(component.locator("canvas")).toHaveCount(chartType==="ewma"?1:2);
  for(const canvas of await component.locator("canvas").all()) expect(await canvas.evaluate((node)=>{
    const element=node as HTMLCanvasElement;
    return element.getContext("2d")?.getImageData(0,0,element.width,element.height).data.some((n,i)=>i%4===3&&n>0);
  })).toBe(true);
  await component.getByRole("button",{name:"Show / hide chart data",exact:true}).click();
  await expect(component.getByRole("button",{name:"Chart data",exact:true})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});

test("localized memory-chart inputs remain usable in a narrow dark dialog",async({mount,page})=>{
  await page.setViewportSize({width:460,height:900});
  const component=await mount(<ControlChartHarness mode="dialog" locale="zh-CN" dark />);
  await component.getByRole("combobox",{name:"控制图类型",exact:true}).selectOption("cusum");
  await component.getByRole("spinbutton",{name:"历史目标均值",exact:true}).fill("0");
  await component.getByRole("spinbutton",{name:"历史过程标准差",exact:true}).fill("1");
  await expect(component.getByRole("button",{name:"应用",exact:true})).toBeEnabled();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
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
  await expect(component.getByRole("textbox",{name:"Analysis name",exact:true})).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(component.getByRole("button",{name:"Apply",exact:true})).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(component.getByRole("textbox",{name:"Analysis name",exact:true})).toBeFocused();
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
  const methods=component.getByRole("button",{name:"Method and assumptions",exact:true});
  await expect(methods).toHaveAttribute("aria-expanded","false");
  await methods.click();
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
