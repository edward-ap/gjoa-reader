import test from 'node:test';
import assert from 'node:assert/strict';
import { expect } from '@playwright/test';
import { fixture } from './shell-fixture.mjs';
import { testArtifact } from './test-artifacts.mjs';
const button = (p, name) => p.getByRole('button', { name, exact: true });
const control = (p, name) => p.locator(`[data-dui-control-id="${name}"]`);
const ready = p => expect(control(p, 'readerViewHost')).toHaveAttribute('data-render-status', 'ready');
const treeRow = (p,id) => p.locator(`[data-dui-control-id=libraryTree] [data-library-id="${id}"]`);
async function resourceAction(p,id,name) {
  await treeRow(p,id).locator('xpath=ancestor::*[@role="row"][1]').getByRole('button',{name:/^Actions for/}).click();
  await p.getByRole('menuitem',{name:new RegExp(`^${name}(?:$|\\s)`)}).click();
}

test('360px compact controls keep editable pages and zoom menu, with side-tab Library and no drawing or spread', { timeout: 30000 }, async () => {
  await fixture(async p => {
    const errors=[]; p.on('pageerror',e=>errors.push(String(e)));
    await p.locator('[data-compact-book="book:1"] .reader-compact-book-open').click(); await ready(p);
    await expect(button(p,'Library')).toHaveAttribute('aria-expanded','false');
    const strip=control(p,'readingActions');
    assert.ok(await strip.evaluate(el=>el.scrollWidth<=el.clientWidth+1));
    for(const id of ['libraryToggle','previous','next','zoomPercent','zoomIn','zoomOut','facing','annotations']) await expect(control(p,id)).toBeHidden();
    await expect(button(p,'Settings')).toBeInViewport();
    const pageNumber=p.getByRole('textbox',{name:'Page number',exact:true});
    await pageNumber.fill('4'); await pageNumber.press('Enter'); await ready(p); await expect(pageNumber).toHaveValue('4');
    await button(p,'Zoom options').click(); await p.getByRole('menuitem',{name:'150%',exact:true}).click(); await ready(p);
    await expect(p.locator('.reader-view-host')).toHaveAttribute('data-zoom','1.5');
    await button(p,'Continuous Pages').click();await ready(p);await expect(button(p,'Continuous Pages')).toHaveAttribute('aria-pressed','true');
    await button(p,'Single Page').click();await ready(p);
    await p.locator('.reader-scroll:visible').first().focus();await p.keyboard.press('ArrowRight');await ready(p);
    await expect(pageNumber).toHaveValue('5');
    await p.screenshot({path:testArtifact('compact/reading-360.png')});
    await button(p,'Library').click();await expect(button(p,'Import book')).toBeInViewport();
    await expect(control(p,'readingStatusbar').getByRole('button',{name:'Import book',exact:true})).toHaveCount(0);
    await button(p,'Import book').click();await expect(p.getByRole('dialog',{name:'Import Books',exact:true})).toBeVisible();
    await p.getByRole('dialog').getByRole('contentinfo').getByRole('button',{name:'Close',exact:true}).click();
    assert.deepEqual(errors,[]);
  },{width:360,height:720});
});

test('narrowing an active spread exits painting and preserves the page while restoring wide controls', {timeout:30000},async()=>{
  await fixture(async p=>{
    await p.locator('[data-library-id="book:1"]').first().dblclick();await ready(p);
    const pageNumber=p.getByRole('textbox',{name:'Page number',exact:true});await pageNumber.fill('4');await pageNumber.press('Enter');await ready(p);
    await button(p,'Facing Pages').click();await ready(p);
    const before=await pageNumber.inputValue();
    await button(p,'Annotations').click();await expect(button(p,'Annotations')).toHaveAttribute('aria-expanded','true');
    await p.setViewportSize({width:400,height:720});await ready(p);
    await expect(button(p,'Single Page')).toHaveAttribute('aria-pressed','true');
    await expect(control(p,'annotations')).toHaveAttribute('aria-expanded','false');
    await expect(control(p,'facing')).toBeHidden();await expect(pageNumber).toHaveValue(before);
    await p.setViewportSize({width:1100,height:850});await ready(p);
    await expect(button(p,'Facing Pages')).toBeVisible();await expect(button(p,'Annotations')).toBeVisible();
    await expect(pageNumber).toHaveValue(before);
    assert.equal(await p.evaluate(()=>calls.filter(x=>x.command==='save_page_annotations').length),0,'leaving editing does not overwrite marks');
  });
});

test('wide Library has one header and only Import before Recent; row menus retain commands', {timeout:40000},async()=>{
  await fixture(async p=>{
    const errors=[];p.on('pageerror',e=>errors.push(String(e)));
    await expect(control(p,'libraryCommands')).toHaveCount(0);
    await expect(control(p,'libraryActions').getByRole('button')).toHaveCount(1);
    await expect(p.locator('.dui-tree-explorer__header')).toBeHidden();
    const title=p.locator('.reader-library-panel .dui-window-header__title');await expect(title).toHaveText('Library');
    const inset=await title.evaluate(el=>{const r=document.createRange();r.selectNodeContents(el);return r.getBoundingClientRect().left-el.parentElement.getBoundingClientRect().left;});
    assert.ok(inset>=6&&inset<=24,`Library title inset ${inset}`);
    const order=await p.locator('[data-dui-control-id=leftDockContent]').evaluate(el=>[...el.children].filter(e=>getComputedStyle(e).display!=='none').map(e=>e.className));
    assert.ok(order[0].includes('reader-library-actions'));assert.ok(order[1].includes('recent-group'));assert.ok(order[2].includes('tree-group'));
    await resourceAction(p,'book:1','Open');await ready(p);
    await resourceAction(p,'book:1','Rename');await p.getByRole('textbox',{name:'Name',exact:true}).fill('A reading book');await button(p,'OK').click();
    await expect(treeRow(p,'book:1')).toContainText('A reading book');
    await resourceAction(p,'book:1','Delete');await expect(p.getByRole('dialog',{name:'Delete Book',exact:true})).toBeVisible();await button(p,'Cancel').click();
    await expect(treeRow(p,'book:1')).toBeVisible();
    await p.screenshot({path:testArtifact('library/simplified-panel.png')});
    assert.deepEqual(errors,[]);
  });
});

const compactRow = (p, id = 1) => p.locator(`[data-compact-book="book:${id}"]`);
const tapBook = (p, id = 1) => compactRow(p,id).locator('.reader-compact-book-open').click();
async function swipe(p, id=1, dx=-120, dy=0) {
  await compactRow(p,id).locator('.reader-compact-book-open').hover();
  const box=await compactRow(p,id).locator('.reader-compact-book-open').boundingBox();
  const x=box.x+box.width*.7,y=box.y+box.height/2;
  await p.mouse.move(x,y);await p.mouse.down();await p.mouse.move(x+dx,y+dy,{steps:8});await p.mouse.up();
}
test('compact Library flattens nested books and toggles the actual open book by a single tap', {timeout:30000},async()=>{
  await fixture(async p=>{
    await resourceAction(p,'mylib','New Folder');await p.getByRole('textbox',{name:'Name',exact:true}).fill('Hidden shelf');await button(p,'OK').click();
    const tree=p.locator('[data-dui-control-id=libraryTree]');
    await resourceAction(p,'book:1','Cut');await resourceAction(p,'folder:1','Paste');
    await p.setViewportSize({width:360,height:720});
    await expect(control(p,'libraryCommands')).toHaveCount(0);await expect(tree).toBeHidden();
    await expect(control(p,'recentBooks')).toBeHidden();await expect(p.locator('[data-compact-book]')).toHaveCount(7);
    await expect(compactRow(p)).toBeVisible();
    await tapBook(p);await ready(p);await expect(button(p,'Library')).toHaveAttribute('aria-expanded','false');
    await button(p,'Library').click();await expect(compactRow(p).locator('.reader-compact-book-open')).toHaveAttribute('aria-pressed','true');
    await tapBook(p);await expect(p.getByRole('textbox',{name:'Page number',exact:true})).toHaveValue('');
    await expect(compactRow(p).locator('.reader-compact-book-open')).toHaveAttribute('aria-pressed','false');
    await expect(button(p,'Library')).toHaveAttribute('aria-expanded','true');
    await tapBook(p,2);await ready(p);await button(p,'Library').click();
    await expect(compactRow(p,2).locator('.reader-compact-book-open')).toHaveAttribute('aria-pressed','true');
    await expect(compactRow(p).locator('.reader-compact-book-open')).toHaveAttribute('aria-pressed','false');
    await p.setViewportSize({width:1100,height:850});await expect(tree).toBeVisible();
    await expect(tree.locator('[data-library-id="folder:1"]')).toContainText('Hidden shelf');
    assert.equal(await p.evaluate(()=>snapshot.items.find(i=>i.id===1).folderId),1);
    const number=p.getByRole('textbox',{name:'Page number',exact:true});await number.fill('5');await number.press('Enter');await ready(p);
    await expect.poll(()=>p.evaluate(()=>snapshot.items.find(i=>i.id===2).pageIndex)).toBe(4);
    await p.setViewportSize({width:360,height:720});
    await expect(compactRow(p,2).locator('progress')).toHaveJSProperty('value',50);
  });
});
test('holding a compact title edits inline without opening; empty names, Escape and vertical drags are safe', {timeout:30000},async()=>{
  await fixture(async p=>{
    const title=compactRow(p).locator('.reader-compact-book-open');
    await title.hover();await p.mouse.down();await p.waitForTimeout(600);await p.mouse.up();
    const name=p.getByRole('textbox',{name:'Name',exact:true});await expect(name).toBeVisible();
    await p.screenshot({path:testArtifact('compact/inline-rename-360.png')});
    assert.equal(await p.evaluate(()=>calls.filter(c=>c.command==='open_library_item').length),0);
    await name.fill('');await name.press('Enter');await expect(p.getByText('Enter a name.',{exact:true})).toBeVisible();
    await name.fill('Cancelled title');await name.press('Escape');await expect(name).toHaveCount(0);await expect(title).toContainText('Book 1');
    await title.focus();await p.keyboard.press('F2');await name.fill('Keyboard cancel');await button(p,'Cancel').focus();await p.keyboard.press('Enter');
    await expect(name).toHaveCount(0);await expect(title).toContainText('Book 1');
    await title.focus();await p.keyboard.press('F2');await name.fill('Pocket edition');await name.press('Enter');
    await expect(title).toHaveText('Pocket edition');await expect(name).toHaveCount(0);
    assert.equal(await p.evaluate(()=>calls.filter(c=>c.command==='rename_library_item').length),1);
    await swipe(p,1,0,25);await p.waitForTimeout(600);await expect(name).toHaveCount(0);
    assert.equal(await p.evaluate(()=>calls.filter(c=>c.command==='open_library_item').length),0);
    await p.screenshot({path:testArtifact('compact/flat-library-360.png')});
  },{width:360,height:720});
});
test('compact swipe reveals a delete action, requires confirmation, and closes the deleted open book', {timeout:30000},async()=>{
  await fixture(async p=>{
    p.setDefaultTimeout(5000);
    await swipe(p);const remove=compactRow(p).getByRole('button',{name:/^Delete /});await expect(remove).toBeVisible();
    await remove.hover();await expect(remove).toHaveCSS('background-color','rgb(180, 35, 45)');
    await p.screenshot({path:testArtifact('compact/swipe-360.png')});
    assert.equal(await p.evaluate(()=>calls.filter(c=>c.command==='delete_library_resource').length),0);
    assert.equal(await p.evaluate(()=>calls.filter(c=>c.command==='open_library_item').length),0);
    await remove.click();await expect(p.getByRole('dialog',{name:'Delete Book',exact:true})).toBeVisible();await button(p,'Cancel').click();
    await tapBook(p);await ready(p);await button(p,'Library').click();
    await swipe(p);await compactRow(p).getByRole('button',{name:/^Delete /}).click();await button(p,'OK').click();
    await expect(compactRow(p)).toHaveCount(0);await expect(p.getByRole('textbox',{name:'Page number',exact:true})).toHaveValue('');
    assert.equal(await p.evaluate(()=>snapshot.items.length),6);
    assert.equal(await p.evaluate(()=>calls.filter(c=>c.command==='delete_library_resource').length),1);
    await expect(compactRow(p,2)).toBeVisible();
  },{width:360,height:720});
});

test('touch cancellation and vertical scrolling do not rename or activate books; touch swipe and hold work', {timeout:30000},async()=>{
  await fixture(async p=>{
    const client=await p.context().newCDPSession(p);
    await client.send('Emulation.setTouchEmulationEnabled',{enabled:true});
    const title=compactRow(p,6).locator('.reader-compact-book-open');await title.hover();const b=await title.boundingBox();
    const point={x:b.x+b.width*.7,y:b.y+b.height/2};
    const touch=(type,points=[])=>client.send('Input.dispatchTouchEvent',{type,touchPoints:points});
    await touch('touchStart',[point]);await touch('touchCancel');await p.waitForTimeout(600);
    await expect(p.getByRole('textbox',{name:'Name',exact:true})).toHaveCount(0);
    await touch('touchStart',[point]);await touch('touchMove',[{x:point.x,y:point.y+35}]);await touch('touchEnd');await p.waitForTimeout(600);
    assert.equal(await p.evaluate(()=>calls.filter(c=>c.command==='open_library_item').length),0);
    await expect(p.getByRole('textbox',{name:'Name',exact:true})).toHaveCount(0);
    await touch('touchStart',[point]);for(let d=20;d<=120;d+=20)await touch('touchMove',[{x:point.x-d,y:point.y}]);await touch('touchEnd');
    await expect(compactRow(p,6).getByRole('button',{name:/^Delete /})).toBeVisible();
    await p.keyboard.press('Escape');
    await title.hover();const next=await title.boundingBox();
    await touch('touchStart',[{x:next.x+80,y:next.y+30}]);await p.waitForTimeout(600);await touch('touchEnd');
    await expect(p.getByRole('textbox',{name:'Name',exact:true})).toBeVisible();
    await p.setViewportSize({width:1100,height:850});await expect(p.getByRole('textbox',{name:'Name',exact:true})).toHaveCount(0);
    assert.equal(await p.evaluate(()=>calls.filter(c=>c.command==='open_library_item').length),0);
  },{width:360,height:720});
});

test('inline rename keeps a failed draft and safely finishes a pending save after widening', {timeout:30000},async()=>{
  await fixture(async p=>{
    const errors=[];p.on('pageerror',e=>errors.push(String(e)));
    await p.evaluate(()=>{
      const original=window.__TAURI__.core.invoke;let attempts=0;
      window.__TAURI__.core.invoke=async(command,args)=>{
        if(command==='rename_library_item') {
          if(++attempts===1)throw Error('Synthetic write failure');
          await new Promise(resolve=>window.finishRenameSave=resolve);
        }
        return original(command,args);
      };
    });
    await compactRow(p).locator('.reader-compact-book-open').focus();await p.keyboard.press('F2');
    const name=p.getByRole('textbox',{name:'Name',exact:true});await name.fill('Saved after widening');await button(p,'Save name').click();
    await expect(p.getByText('Synthetic write failure',{exact:true})).toBeVisible();await expect(name).toHaveValue('Saved after widening');
    await button(p,'Save name').click();await expect(button(p,'Save name')).toBeDisabled();
    await p.setViewportSize({width:1100,height:850});await expect(name).toHaveCount(0);
    await p.evaluate(()=>window.finishRenameSave());
    await expect(p.locator('[data-dui-control-id=libraryTree] [data-library-id="book:1"]')).toContainText('Saved after widening');
    assert.deepEqual(errors,[]);
  },{width:360,height:720});
});
