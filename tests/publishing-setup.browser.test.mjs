import test from 'node:test';
import assert from 'node:assert/strict';
import { expect } from '@playwright/test';
import { fixture } from './shell-fixture.mjs';
import { testArtifact } from './test-artifacts.mjs';
const dialog = page => page.getByRole('dialog', { name: 'Choose your book pages', exact: true });
const stored = page => page.evaluate(() => JSON.parse(localStorage.getItem('test-settings')));

test('first launch chooses phone pages before import guidance and persists across empty-library restarts', { timeout: 30000 }, async () => {
  await fixture(async page => {
    const errors = []; page.on('pageerror', error => errors.push(String(error)));
    const setup = dialog(page); await expect(setup).toBeVisible();
    await expect(page.locator('.reader-import-empty')).toHaveCount(0);
    await page.keyboard.press('Escape'); await expect(setup).toBeVisible();
    await setup.getByRole('combobox', { name: 'Page format', exact: true }).selectOption({ label: 'Phone — narrow, centered images' });
    await setup.getByRole('spinbutton', { name: 'Text size', exact: true }).fill('23');
    await expect(setup.getByRole('img')).toHaveAttribute('aria-label', 'Page proportions: 360 by 720');
    await expect(setup.getByText('360 × 720 · Literata 23', { exact: true })).toBeVisible();
    await page.screenshot({ path: testArtifact('publishing/phone-setup.png') });
    await setup.getByRole('button', { name: 'Continue', exact: true }).click();
    await expect(setup).toHaveCount(0);
    assert.deepEqual((await stored(page)).publishingProfile, { formFactor: 'phone', width: 360, height: 720, fontSize: 23 });
    await expect(page.locator('.reader-import-empty')).toHaveCount(1);
    await page.reload(); await expect(page.locator('.reader-import-empty')).toHaveCount(1);
    await expect(dialog(page)).toHaveCount(0);
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await page.getByRole('button', { name: 'Restore Defaults', exact: true }).click();
    await page.getByRole('button', { name: 'OK', exact: true }).click();
    assert.equal((await stored(page)).publishingProfile.fontSize, 23, 'appearance reset retains publishing choices');
    assert.deepEqual(errors, []);
  }, undefined, { emptyLibrary: true, firstRun: true });
});

test('custom page setup validates input and keeps a failed save open for retry', { timeout: 30000 }, async () => {
  await fixture(async page => {
    const setup = dialog(page); await expect(setup).toBeVisible();
    await setup.getByRole('combobox', { name: 'Page format', exact: true }).selectOption({ label: 'Custom size' });
    const width = setup.getByRole('spinbutton', { name: 'Page width', exact: true });
    await width.fill('200');
    await setup.getByRole('button', { name: 'Continue', exact: true }).click();
    await expect(setup.getByRole('alert')).toContainText('whole numbers');
    assert.equal(await stored(page), null);
    await width.fill('460');
    await setup.getByRole('spinbutton', { name: 'Page height', exact: true }).fill('760');
    await setup.getByRole('spinbutton', { name: 'Text size', exact: true }).fill('24');
    await page.evaluate(() => {
      const invoke = __TAURI__.core.invoke; let fail = true;
      __TAURI__.core.invoke = (command, args) => {
        if (command === 'save_settings' && fail) { fail = false; throw Error('Disk full'); }
        return invoke(command, args);
      };
    });
    await setup.getByRole('button', { name: 'Continue', exact: true }).click();
    await expect(setup.getByRole('alert')).toHaveText('Disk full');
    await expect(page.locator('.reader-import-empty')).toHaveCount(0);
    await setup.getByRole('button', { name: 'Continue', exact: true }).click();
    await expect(setup).toHaveCount(0);
    assert.deepEqual((await stored(page)).publishingProfile, { formFactor: 'custom', width: 460, height: 760, fontSize: 24 });
  }, { width: 720, height: 820 }, { emptyLibrary: true, firstRun: true });
});

test('an existing tutorial-complete profile does not reopen setup when the library is empty', { timeout: 30000 }, async () => {
  await fixture(async page => {
    await expect(dialog(page)).toBeVisible();
    await page.evaluate(() => localStorage.setItem('test-ui-settings', JSON.stringify({ tutorialCompleted: true })));
    await page.reload();
    await expect(page.getByRole('button', { name: 'Import book', exact: true })).toBeVisible();
    await expect(dialog(page)).toHaveCount(0);
  }, undefined, { emptyLibrary: true, firstRun: true });
});
