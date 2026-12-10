import { expect, test } from "@playwright/experimental-ct-react";

import { WorkspaceDataLinkHarness } from "./WorkspaceDataLinkHarness";

test.beforeEach(async ({ page }) => {
  await page.evaluate(() => Object.assign(window, { __APP_VERSION__: "0.0.0-test" }));
});

test("right-click deletion closes the active DataLink draft and retains the other draft after reload", async ({ mount, page }) => {
  const workspace = await mount(<WorkspaceDataLinkHarness />);
  for (const host of ["first.fixture", "second.fixture"]) {
    await workspace.getByRole("button", { name: "File", exact: true }).click();
    await workspace.getByText("DataLink...", { exact: true }).click();
    await workspace.getByLabel("Host", { exact: true }).fill(host);
  }
  const first = workspace.getByRole("button", { name: "DataLink 1", exact: true });
  await first.click();
  await expect(workspace.getByLabel("Host", { exact: true })).toHaveValue("first.fixture");

  await first.click({ button: "right" });
  await page.locator(".sp-ctx-menu").getByText("Delete", { exact: true }).click();
  await expect(workspace.getByLabel("Host", { exact: true })).toHaveCount(0);
  await expect(workspace.getByRole("button", { name: /^DataLink \d+$/ })).toHaveCount(1);

  await workspace.unmount();
  const reopened = await mount(<WorkspaceDataLinkHarness />);
  await expect(reopened.getByRole("button", { name: /^DataLink \d+$/ })).toHaveCount(1);
  await reopened.getByRole("button", { name: "DataLink 1", exact: true }).click();
  await expect(reopened.getByLabel("Host", { exact: true })).toHaveValue("second.fixture");
});

test("a read-only project disables deletion in the DataLink draft menu", async ({ mount, page }) => {
  const workspace = await mount(<WorkspaceDataLinkHarness readOnly />);
  await workspace.getByRole("button", { name: "DataLink 1", exact: true }).click({ button: "right" });
  const action = page.locator(".sp-ctx-menu").getByText("Delete", { exact: true });
  await expect(action).toHaveClass(/sp-ctx-item-disabled/);
  await action.dispatchEvent("click");
  await expect(workspace.getByRole("button", { name: /^DataLink \d+$/ })).toHaveCount(2);
});

test("opening a downstream document clears the active DataLink", async ({ mount, page }) => {
  await page.evaluate(() => sessionStorage.clear());
  const workspace = await mount(<WorkspaceDataLinkHarness />);
  await workspace.getByRole("button", { name: "File", exact: true }).click();
  await workspace.getByText("DataLink...", { exact: true }).click();
  const dataLink = workspace.getByRole("button", { name: "DataLink 1", exact: true });
  await expect(dataLink).toHaveAttribute("aria-pressed", "true");
  await expect(workspace.getByRole("heading", { name: "DataLink 1", exact: true })).toBeVisible();
  await workspace.getByRole("button", { name: "Activate downstream document" }).click();
  await expect(dataLink).toHaveAttribute("aria-pressed", "false");
  await expect(workspace.getByRole("heading", { name: "DataLink 1", exact: true })).toHaveCount(0);
});

test("Content keeps one linked-table refresh action and leaves project refresh in File", async ({ mount, page }) => {
  const workspace = await mount(<WorkspaceDataLinkHarness linkedTable />);
  const row = workspace.getByTestId("directory-document-returns");
  await expect(row.getByRole("button", { name: "Refresh: returns" })).toBeVisible();
  await expect(row.getByRole("button", { name: "Reimport DataLink: returns" })).toHaveCount(0);
  await expect(workspace.locator(".dataset-list").getByText(/Refresh all DataLinks|Refresh results/)).toHaveCount(0);

  await row.click({ button: "right" });
  await expect(page.locator(".sp-ctx-menu").getByText("Reimport DataLink", { exact: true })).toBeVisible();
  await workspace.getByRole("button", { name: "File", exact: true }).click();
  await expect(workspace.getByText("Refresh all DataLinks", { exact: true })).toBeVisible();
  await workspace.getByText("Refresh results (1)", { exact: true }).click();
  const outcome = workspace.getByText("returns: Refreshed", { exact: true });
  await expect(outcome).toBeVisible();
  await workspace.getByRole("button", { name: "Close", exact: true }).click();
  await expect(outcome).toHaveCount(0);
});
