import test from 'node:test';
import assert from 'node:assert/strict';
import { chromium } from '@playwright/test';
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { expect } from '@playwright/test';
import { fixture } from './shell-fixture.mjs';
import { testArtifact } from './test-artifacts.mjs';

test('fixed percentages survive resize: centered paper, exact edge fit and overflow without gutters', {timeout:60000},async()=>{
  await fixture(async p=>{
    const host=p.locator('[data-dui-control-id=readerViewHost]');
    const ready=()=>expect(host).toHaveAttribute('data-render-status','ready');
    await p.locator('[data-dui-control-id=libraryTree] [data-library-id="book:1"]').dblclick();await ready();
    await expect(host).toHaveAttribute('data-pan-y','0');
    assert.equal(await host.locator('.reader-scroll').evaluate(el=>el.scrollTop),0,'a new book starts at the page top, not the page center');
    await p.getByRole('button',{name:'Library',exact:true}).click();
    const input=p.getByRole('textbox',{name:'Page number',exact:true});await input.fill('4');await input.press('Enter');await ready();
    const zoomInput=p.getByRole('textbox',{name:'Zoom percentage',exact:true});
    await expect(zoomInput).toHaveValue('100%');
    for(const percent of [100,125,75]){
      await p.setViewportSize({width:1100,height:850});await expect(zoomInput).toBeVisible();
      await zoomInput.fill(`${percent}%`);await zoomInput.press('Enter');
      const paperWidth=800*percent/100,paperHeight=1120*percent/100;
      for(const [width,height] of [[paperWidth+240,paperHeight+244],[paperWidth,paperHeight+44],
        [paperWidth-100,paperHeight+44],[paperWidth,paperHeight-56],[paperWidth-100,paperHeight-56],
        [paperWidth+300,paperHeight+344]]){
        await p.setViewportSize({width,height});
        await expect.poll(()=>host.evaluate((h,{percent,width,height})=>{
          const v=h.querySelector('[data-dui-control-id=pageViewport]'),s=h.querySelector('.reader-scroll'),r=v.getBoundingClientRect();
          const zoom=Number(h.dataset.zoom),w=800*zoom,t=1120*zoom,x=Number(h.dataset.panX),y=Number(h.dataset.panY);
          return zoom===percent/100 && h.clientWidth===width && h.clientHeight===height-44 && r.left===0 && r.right===width &&
            s.clientWidth===width && s.clientHeight===height-44 &&
            (w>width || Math.abs(x-(width-w)/2)<.1) &&
            (t>height-44 || Math.abs(y-(height-44-t)/2)<.1) &&
            (s.scrollWidth>s.clientWidth)===(w>width) && (s.scrollHeight>s.clientHeight)===(t>height-44);
        },{percent,width,height})).toBe(true);
        await ready();await expect(input).toHaveValue('4');
        await expect(host.locator('.reader-scroll')).toHaveCSS('scrollbar-width','none');
        if(width>=640)await expect(zoomInput).toHaveValue(`${percent}%`);
        if(percent===100 && width===paperWidth)await p.screenshot({path:testArtifact(`viewport/fixed-100-${height}.png`)});
      }
    }
    await p.setViewportSize({width:1100,height:850});await ready();
    // Fit chooses a percentage once; growing the window must expose margins.
    for(const action of ['Fit','Fit Width','Actual']){
      await p.getByRole('button',{name:'Zoom options',exact:true}).click();
      await p.getByRole('menuitem',{name:action,exact:true}).click();await ready();
      const zoom=await host.getAttribute('data-zoom');
      await p.setViewportSize({width:1200,height:950});await ready();
      await expect(host).toHaveAttribute('data-zoom',zoom);
      await p.setViewportSize({width:1100,height:850});await ready();
    }
  });
});

test('continuous pages keep their percentage and center without compulsory padding on resize', {timeout:40000},async()=>{
  await fixture(async p=>{
    const host=p.locator('[data-dui-control-id=readerViewHost]');
    await p.locator('[data-library-id="book:1"]').dblclick();
    await expect(host).toHaveAttribute('data-render-status','ready');
    await p.getByRole('button',{name:'Library',exact:true}).click();
    await p.getByRole('button',{name:'Continuous Pages',exact:true}).click();
    const input=p.getByRole('textbox',{name:'Page number',exact:true});await input.fill('4');await input.press('Enter');
    for(const [width,height] of [[1100,1400],[800,1164],[700,1044],[1300,1500]]){
      await p.setViewportSize({width,height});
      await expect.poll(()=>p.locator('.reader-continuous').evaluate(el=>{
        const s=el.querySelector('.reader-scroll'),v=el.querySelector('canvas'),ctx=v.getContext('2d');
        return {width:s.clientWidth,height:s.clientHeight,cache:JSON.parse(el.dataset.pageWindow).length,
          edge:Array.from(ctx.getImageData(0,20,1,1).data)};
      })).toMatchObject({width,height:height-44});
      await expect(host).toHaveAttribute('data-render-status','ready');await expect(input).toHaveValue('4');
      await expect(p.getByRole('textbox',{name:'Zoom percentage',exact:true})).toHaveValue('100%');
      const view=await p.locator('.reader-continuous').evaluate(el=>JSON.parse(el.dataset.pageWindow));assert.ok(view.length<=3);
      if(width>800 && height-44>1120){
        await expect.poll(()=>p.locator('.reader-continuous canvas').evaluate((c,{width,height})=>{
          const ctx=c.getContext('2d'),x=Math.round((width-800)/2),y=Math.round((height-44-1120)/2);
          return {paper:Array.from(ctx.getImageData(x+40,y+20,1,1).data),
            left:ctx.getImageData(5,y+20,1,1).data[3],above:ctx.getImageData(x+40,5,1,1).data[3]};
        },{width,height})).toEqual({paper:[245,245,245,255],left:0,above:0});
      }
      if(width===800)await expect.poll(()=>p.locator('.reader-continuous canvas').evaluate(c=>Array.from(c.getContext('2d').getImageData(0,20,1,1).data))).toEqual([245,245,245,255]);
    }
    await p.getByRole('button',{name:'Zoom options',exact:true}).click();
    await p.getByRole('menuitem',{name:'Fit Width',exact:true}).click();
    const zoom=p.getByRole('textbox',{name:'Zoom percentage',exact:true}),value=await zoom.inputValue();
    await p.setViewportSize({width:900,height:1000});await expect(zoom).toHaveValue(value);
    await p.getByRole('button',{name:'Single Page',exact:true}).click();
    await expect(zoom).toHaveValue(value);await expect(input).toHaveValue('4');
  });
});

test('real host: fit/resize, native scroll, pan sync, manual scale, lifecycle and no decode on pan', { timeout: 40000 }, async () => {
  const root = resolve('dist');
  const server = createServer(async (request, response) => {
    const path = resolve(root, `.${decodeURIComponent(new URL(request.url, 'http://localhost').pathname)}`);
    if (!path.startsWith(root)) { response.writeHead(403).end(); return; }
    try {
      response.setHeader('Content-Type', path.endsWith('.js') ? 'text/javascript' : path.endsWith('.css') ? 'text/css' : 'text/html');
      response.end(await readFile(path));
    } catch { response.writeHead(404).end(); }
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  let browser;
  try {
    browser = await chromium.launch({ channel: 'msedge', headless: true });
    const page = await browser.newPage({ viewport: { width: 1000, height: 900 } });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(`http://127.0.0.1:${server.address().port}/index.html`);
    // Do not use the app controller: exercise the actual host with a tiny test raster.
    await page.evaluate(async () => {
      const { ReaderViewHost } = await import('./reader-view-host.js');
      const { Panel } = await import('taet-ui');
      window.testOwner = new Panel(document.body, { width: 800, height: 600 });
      window.testHost = new ReaderViewHost();
      testOwner.add(testHost);
      window.testRenders = 0;
      window.testChanges = 0;
      testHost.viewport.events.on('viewportChange', () => testChanges++);
      testHost.showPage({ width: 1600, height: 2400 }, () => { testRenders++; return { image: new ImageData(16, 24) }; }, { opening: true });
      if (testHost.viewport.zoom !== 1) throw Error('Reader opens at 100%');
      testHost.fit('fit');
    });
    // The app above occupies a full screen. Test host is a separate fixed overlay.
    await page.addStyleTag({ content: 'body > .dui-panel { position:fixed;inset:0; }' });
    const wait = () => page.waitForFunction(() => testHost.viewport.renderStatus === 'ready');
    const snapshot = () => page.evaluate(() => ({ ...testHost.getViewState(), renders: testRenders, changes: testChanges,
      clientWidth: testHost.scroller.clientWidth, clientHeight: testHost.scroller.clientHeight,
      scrollWidth: testHost.scroller.scrollWidth, scrollHeight: testHost.scroller.scrollHeight }));
    await wait();
    await page.waitForTimeout(150);
    const fit = await snapshot();
    assert.equal(fit.fitMode, 'manual');
    assert.equal(fit.scrollWidth, fit.clientWidth);
    assert.equal(fit.scrollHeight, fit.clientHeight);
    assert.ok(fit.pan.x > 0);
    const assertCentered = async () => {
      const margins = await page.evaluate(() => {
        const host = testHost.viewport.element.getBoundingClientRect();
        const surface = testHost.surfaceLayer.getBoundingClientRect();
        const left = surface.left + testHost.viewport.pan.x;
        const right = left + testHost.viewport.contentSize.width * testHost.viewport.zoom;
        return { left: left - host.left, right: host.right - right };
      });
      assert.ok(Math.abs(margins.left - margins.right) <= 1, JSON.stringify(margins));
    };
    await assertCentered();
    await page.evaluate(() => testOwner.setSize(630, 900));
    await wait(); await page.waitForTimeout(150);
    await assertCentered();
    await page.evaluate(() => testOwner.setSize(700, 500));
    await wait();
    await page.waitForTimeout(150);
    assert.equal((await snapshot()).fitMode, 'manual');
    assert.equal((await snapshot()).zoom, fit.zoom);
    await page.evaluate(() => testHost.fit('fit-width'));
    await wait();
    await page.waitForTimeout(200);
    const fitWidth = await snapshot();
    assert.equal(fitWidth.scrollWidth, fitWidth.clientWidth);
    assert.ok(fitWidth.scrollHeight > fitWidth.clientHeight);
    await assertCentered();
    await page.evaluate(() => testHost.viewport.setZoom(1.5));
    await wait();
    await page.waitForTimeout(200);
    const manual = await snapshot();
    assert.equal(manual.zoom, 1.5);
    assert.equal(manual.scrollWidth, 2400);
    assert.equal(manual.scrollHeight, 3600);
    await page.evaluate(() => { testHost.scroller.scrollLeft = 123; testHost.scroller.scrollTop = 234; });
    await page.waitForTimeout(100);
    assert.deepEqual((await snapshot()).pan, { x: -123, y: -234 });
    await page.evaluate(() => testHost.viewport.panTo(-350, -500));
    await page.waitForTimeout(100);
    assert.deepEqual((await snapshot()).scroll, { left: 350, top: 500 });
    assert.equal((await snapshot()).renders, manual.renders, 'pan never requests a raster');
    await page.evaluate(() => testOwner.setSize(850, 700));
    await wait();
    await page.waitForTimeout(200);
    assert.equal((await snapshot()).fitMode, 'manual');
    assert.equal((await snapshot()).zoom, 1.5);
    assert.ok((await snapshot()).changes < 30, 'bounded event count, no feedback loop');
    // A near-square facing spread used to alternate between scrollbar/no scrollbar:
    // the changed client width refit its height across the threshold on every frame.
    await page.evaluate(() => {
      testOwner.setSize(468, 356);
      testHost.showPage({ width: 6128, height: 4755 }, () => { testRenders++; return { image: new ImageData(16, 24) }; }, { opening: true });
      testHost.fit('fit-width');
    });
    await wait(); await page.waitForTimeout(200);
    const threshold = await snapshot();
    assert.equal(threshold.scrollWidth, threshold.clientWidth);
    await page.evaluate(() => testOwner.setSize(468, 350));
    await wait(); await page.waitForTimeout(200);
    assert.equal((await snapshot()).clientWidth, threshold.clientWidth, 'vertical gutter must not change fitting width');
    assert.equal((await snapshot()).zoom, threshold.zoom);
    const settled = await snapshot(); await page.waitForTimeout(250);
    assert.equal((await snapshot()).changes, settled.changes, 'resize must settle without a feedback loop');
    await page.evaluate(() => testOwner.destroy());
    assert.equal(await page.evaluate(() => testHost.viewport.destroyed), true);
    assert.deepEqual(errors, []);
  } finally {
    await browser?.close();
    await new Promise(resolve => server.close(resolve));
  }
});
