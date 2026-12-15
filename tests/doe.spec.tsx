import { expect, test } from '@playwright/experimental-ct-react';
import { DoeDialog } from '../src/doe/DoeDialog';

for (const locale of ['en', 'zh-CN', 'zh-TW', 'vi']) {
  test('preview and submit ' + locale, async ({ mount, page }) => {
    if (locale !== 'en') {
      await page.setViewportSize({ width: 680, height: 540 });
      await page.evaluate(lang => localStorage.setItem('sp-locale', lang), locale);
      await page.reload();
      await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'dark'));
    }
    let design: any;
    await mount(<DoeDialog close={() => { }} create={async d => { design = d; }} />);
    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeVisible();
    await expect(dialog.locator('tbody tr')).toHaveCount(8);
    await dialog.getByRole('combobox').selectOption('fraction');
    await expect(dialog.locator('tbody tr')).toHaveCount(4);
    await dialog.locator('textarea').fill('A: 0,1');
    const create = dialog.getByRole('button').last();
    await expect(create).toBeDisabled();
    await dialog.locator('textarea').fill('A: 0,1\nB: 2,3\nC: 4,5');
    await expect(create).toHaveText(({ 'en': 'Create table', 'zh-CN': '创建数据表', 'zh-TW': '建立資料表', vi: 'Tạo bảng' })[locale]!);
    await create.click();
    await expect.poll(() => design?.rows.length).toBe(4);
    expect(design.rows[0].at(-1)).toBeNull();
  });
}
