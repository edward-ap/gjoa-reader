import test from 'node:test';
import assert from 'node:assert/strict';
import { expect } from '@playwright/test';
import { fixture } from './shell-fixture.mjs';

test('WebView default context menus are canceled on the reading surface and editors while Library menus still work', {timeout:30000},async()=>{
  await fixture(async p=>{
    await p.evaluate(()=>{
      window.contextMenuEvents=[];
      document.addEventListener('contextmenu',event=>contextMenuEvents.push({canceled:event.defaultPrevented,trusted:event.isTrusted}));
    });
    const row=p.locator('[data-dui-control-id=libraryTree] [data-library-id="book:1"]');
    await row.dblclick();
    await expect(p.locator('[data-dui-control-id=readerViewHost]')).toHaveAttribute('data-render-status','ready');
    const tab=p.getByRole('button',{name:'Library',exact:true});await tab.click();
    await p.locator('[data-dui-control-id=pageViewport]').click({button:'right',position:{x:400,y:200}});
    await expect.poll(()=>p.evaluate(()=>contextMenuEvents.at(-1))).toEqual({canceled:true,trusted:true});
    await expect(p.getByRole('menu')).toHaveCount(0);
    const number=p.getByRole('textbox',{name:'Page number',exact:true});await number.click({button:'right'});
    await expect.poll(()=>p.evaluate(()=>contextMenuEvents.length)).toBe(2);
    assert.deepEqual(await p.evaluate(()=>contextMenuEvents),[{canceled:true,trusted:true},{canceled:true,trusted:true}]);
    // Keyboard editing/commit remains available without the browser popup.
    await number.fill('3');await number.press('Enter');await expect(number).toHaveValue('3');
    await tab.click();await row.click({button:'right'});
    await expect(p.getByRole('menuitem',{name:/^Rename(?:$|\s)/})).toBeVisible();
    await p.getByRole('menuitem',{name:/^Rename(?:$|\s)/}).click();
    const name=p.getByRole('textbox',{name:'Name',exact:true});await expect(name).toBeVisible();
    await name.click({button:'right'});await expect.poll(()=>p.evaluate(()=>contextMenuEvents.length)).toBe(3);
    assert.deepEqual(await p.evaluate(()=>contextMenuEvents.at(-1)),{canceled:true,trusted:true});
    await name.fill('Edited without browser menus');await name.press('Enter');
    await expect(row).toHaveText('Edited without browser menus');
  });
});
