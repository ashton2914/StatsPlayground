import {test,expect} from '@playwright/experimental-ct-react';
import {TableDirectoryHarness} from './TableDirectoryHarness';
test("content places outputs and views under their actual inputs", async ({ mount }) => {
  const c = await mount(<TableDirectoryHarness />);
  const source = c.getByTestId("directory-document-A");
  await expect(source).toBeVisible();
  for (const id of ["g", "gn", "dist", "fit", "model", "hyp"]) {
    await c.getByTestId(`directory-document-${id}`).click();
    await expect(c.getByTestId("selected")).toHaveText(id);
  }
  await c.getByTestId("directory-document-ab").press("Enter");
  await expect(c.getByTestId("selected")).toHaveText("ab");
  await expect(c.getByTestId("directory-document-B")).toHaveAttribute("aria-expanded", "true");
  await c.getByTestId("directory-document-tab").click();
  await expect(c.getByTestId("selected")).toHaveText("tab");
  await source.dblclick();
  const input = source.locator("input");
  await input.fill("Renamed.spgh");
  await input.press("Enter");
  await expect(c.getByText("Renamed.spgh", { exact: true })).toBeVisible();
});
for(const id of ['A','B','g'])test(`drag ${id} moves the complete group into a renamed folder and back`,async({mount})=>{const c=await mount(<TableDirectoryHarness/>);await c.getByLabel('Folder name').fill('New/Nested');await c.getByTestId(`directory-document-${id}`).dragTo(c.getByTestId('folder'));await expect(c.getByTestId('folder').getByTestId('directory-document-A')).toBeVisible();await expect(c.getByTestId('folder').getByTestId('directory-document-B')).toBeVisible();await expect(c.getByTestId('root').getByTestId('directory-document-X')).toBeVisible();await c.getByTestId('directory-document-B').dragTo(c.getByTestId('root-drop-zone'));await expect(c.getByTestId('root').getByTestId('directory-document-A')).toBeVisible();});
test('failed move preserves visible location, document row cannot receive a group, readonly blocks drag',async({mount})=>{const c=await mount(<TableDirectoryHarness fail/>);await c.getByTestId('directory-document-A').dragTo(c.getByTestId('directory-document-X'));await expect(c.getByTestId('calls')).toHaveText('0');await c.getByTestId('directory-document-B').dragTo(c.getByTestId('folder'));await expect(c.getByRole('alert')).toHaveText('move failed');await expect(c.getByTestId('root').getByTestId('directory-document-B')).toBeVisible();await c.update(<TableDirectoryHarness readOnly/>);await expect(c.getByTestId('directory-document-A')).toHaveAttribute('draggable','false');});

test("a legacy DataLink remains accessible from its table", async ({ mount }) => {
  const c = await mount(<TableDirectoryHarness />);
  const table = c.getByTestId("directory-document-X");
  await expect(table).toBeVisible();
  await c.getByRole("button", { name: "Source: Cell A source", exact: true }).click();
  await expect(c.getByTestId("selected")).toHaveText("X,open");
  await table.getByLabel("Reimport: X").click();
  await expect(c.getByTestId("selected")).toHaveText("X,reimport");
  await c.update(<TableDirectoryHarness readOnly />);
  await expect(table.getByLabel("Reimport: X")).toBeDisabled();
  await expect(table.getByLabel("Refresh: X")).toBeDisabled();
  await expect(c.getByRole("button", { name: "Source: Cell A source", exact: true })).toBeEnabled();
});

test("DataLink shows the persisted refresh time and disables competing actions", async ({ mount, page }) => {
  const content = await mount(<TableDirectoryHarness />);
  const timestamp = content.getByTitle("Last successful refresh");
  await expect(timestamp).toHaveText("Last successful refresh: Not refreshed yet");
  await content.update(<TableDirectoryHarness refreshed busy />);
  const time = await page.evaluate(() => new Date("2026-12-09T05:00:00Z").toLocaleString());
  await expect(timestamp).toHaveText(`Last successful refresh: ${time}`);
  await expect(content.getByLabel("Refresh: X")).toBeDisabled();
  await expect(content.getByLabel("Reimport: X")).toBeDisabled();
  await expect(content.getByLabel("Run Transform: Subset")).toBeDisabled();
});

test("sources, Transform outputs, and Join inputs are visible without duplicating table rows", async ({ mount }) => {
  const c = await mount(<TableDirectoryHarness withDataLinkSources />);
  const first = c.getByTestId("directory-datalink-source-a");
  const second = c.getByTestId("directory-datalink-source-b");
  await first.getByRole("button", { name: "DataLink 1" }).click();
  await expect(c.getByTestId("selected")).toHaveText("source-a");
  await first.getByTestId("directory-document-X").press("Enter");
  await expect(c.getByTestId("selected")).toHaveText("X");
  await expect(c.getByTestId("directory-document-Y")).toHaveCount(1);
  await expect(c.getByTestId("folder").getByTestId("directory-document-Y")).toBeVisible();
  await expect(first.getByTestId("directory-document-Z")).toHaveCount(0);
  await expect(second.getByTestId("directory-document-Z")).toBeVisible();
  await expect(second.getByTestId("directory-document-ab")).toBeVisible();
  await expect(second.getByTestId("directory-document-B")).toBeVisible();
  await expect(first.getByTestId("directory-document-xb")).toBeVisible();
  await expect(first.getByTestId("directory-document-J")).toBeVisible();
  await expect(c.getByTestId("directory-document-B")).toHaveCount(1);
  await first.getByRole("button", { name: "B", exact: true }).click();
  await expect(c.getByTestId("selected")).toHaveText("B");
  await first.getByLabel("Reimport: X").click();
  await expect(c.getByTestId("selected")).toHaveText("X,reimport");
});

test("refreshing a source, a Transform, and an output addresses one node at a time", async ({ mount }) => {
  const content = await mount(<TableDirectoryHarness withDataLinkSources />);
  const refreshes = content.getByTestId("refreshes");
  await content.getByTestId("directory-document-X").getByRole("button", { name: "Refresh: X" }).click();
  await expect(refreshes).toHaveText("source:X");
  await content.getByTestId("directory-document-ab").getByRole("button", { name: "Run Transform: Subset" }).click();
  await expect(refreshes).toHaveText("source:X,ab:B");
  await content.getByTestId("directory-document-B").getByRole("button", { name: "Refresh table: B" }).click();
  await expect(refreshes).toHaveText("source:X,ab:B,ab:B");
  await content.getByTestId("directory-document-J").getByRole("button", { name: "Refresh table: J" }).click();
  await expect(refreshes).toHaveText("source:X,ab:B,ab:B,xb:J");
});
