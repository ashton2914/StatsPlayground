import { expect, test } from '@playwright/experimental-ct-react';
import { DoeEditorHarness } from './DoeEditorHarness';
import { WorkspaceDataLinkHarness } from './WorkspaceDataLinkHarness';

for (const locale of ['en', 'zh-CN', 'zh-TW', 'vi']) {
  test('preview and submit ' + locale, async ({ mount, page }) => {
    if (locale !== 'en') {
      await page.setViewportSize({ width: 680, height: 540 });
      await page.evaluate(lang => localStorage.setItem('sp-locale', lang), locale);
      await page.reload();
      await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'dark'));
    }
    let design: any;
    await mount(<DoeEditorHarness create={async d => { design = d; }} />);
    const editor = page.locator('.doe-editor');
    await expect(editor).toBeVisible();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    const form = await editor.locator('fieldset').boundingBox();
    const preview = await editor.locator('section').boundingBox();
    expect(preview!.width).toBeGreaterThan(440);
    if (locale === 'en') expect(preview!.x).toBeGreaterThanOrEqual(form!.x + form!.width - 1);
    else expect(preview!.y).toBeGreaterThanOrEqual(form!.y + form!.height - 1);
    await expect(editor.locator('.doe-toolbar')).toBeInViewport();
    await expect(editor.locator('tbody tr')).toHaveCount(8);
    await editor.getByRole('combobox').selectOption('fraction');
    await expect(editor.locator('tbody tr')).toHaveCount(4);
    await editor.locator('textarea').fill('A: 0,1');
    const create = editor.getByRole('button').last();
    await expect(create).toBeDisabled();
    await editor.locator('textarea').fill('A: 0,1\nB: 2,3\nC: 4,5');
    await expect(create).toHaveText(({ 'en': 'Create table', 'zh-CN': '创建数据表', 'zh-TW': '建立資料表', vi: 'Tạo bảng' })[locale]!);
    await create.click();
    await expect.poll(() => design?.rows.length).toBe(4);
    expect(design.rows[0].at(-1)).toBeNull();
  });
}

test('new DOE opens a separate project file and restores edits across selections and reload', async ({mount,page}) => {
  await page.evaluate(() => Object.assign(window, { __APP_VERSION__: '0.0.0-test' }));
  await page.setViewportSize({width: 1280, height: 820});
  const workspace = await mount(<WorkspaceDataLinkHarness />);
  for (const number of [1, 2]) {
    await workspace.getByRole('button', { name: 'DOE', exact: true }).click();
    await workspace.getByText('New DOE', {exact:true}).click();
    await expect(workspace.getByRole('button', {name: 'DOE ' + number + '.spdoe', exact:true})).toHaveAttribute('aria-pressed','true');
    if (number === 1) await workspace.locator('.app').screenshot({ path: test.info().outputPath('doe-workspace.png') });
    await workspace.locator('.doe-editor textarea').fill('A: 0,1\nB: 0,' + number);
  }
  await workspace.getByRole('button', {name:'Rename', exact:true}).click();
  const title = workspace.getByRole('textbox', {name:'Rename', exact:true});
  await title.fill('Pressure study');
  await title.press('Enter');
  await expect(workspace.getByText('Pressure study.spdoe')).toBeVisible();
  const first = workspace.getByRole('button', {name: 'DOE 1.spdoe', exact:true});
  await first.click();
  await expect(workspace.locator('.doe-editor textarea')).toHaveValue('A: 0,1\nB: 0,1');
  await workspace.getByText('Activate downstream document').click();
  await expect(workspace.locator('.doe-editor')).toHaveCount(0);
  await workspace.unmount();
  const reopened = await mount(<WorkspaceDataLinkHarness readOnly />);
  await reopened.getByRole('button', {name: 'Pressure study.spdoe', exact:true}).click();
  await expect(reopened.locator('.doe-editor textarea')).toHaveValue('A: 0,1\nB: 0,2');
  await expect(reopened.locator('.doe-editor textarea')).toBeDisabled();
  await expect(reopened.getByText('Create table', {exact:true})).toBeDisabled();
});
