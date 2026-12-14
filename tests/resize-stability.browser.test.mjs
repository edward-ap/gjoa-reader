import test from 'node:test';
import assert from 'node:assert/strict';
import { expect } from '@playwright/test';
import { fixture } from './shell-fixture.mjs';

test('fixed-scale resize retains paper pixels and accepted raster without repeated decoding', {timeout:40000}, async()=>{
  await fixture(async page=>{
    await page.evaluate(async()=>{
      const {ReaderViewHost}=await import('./reader-view-host.js');
      const {Panel}=await import('taet-ui');
      window.resizeOwner=new Panel(document.body,{width:800,height:600});
      resizeOwner.element.style.cssText+=';position:fixed;inset:0;z-index:9999';
      window.resizeHost=new ReaderViewHost();resizeOwner.add(resizeHost);
      window.resizeProof={renders:0,starts:0,frames:[]};
      resizeHost.events.on('renderStart',()=>resizeProof.starts++);
      resizeHost.viewport.events.on('viewportChange',event=>{
        if(event.reason!=='resize'||!resizeHost.viewport.hasRaster)return;
        const canvas=resizeHost.viewport.element.querySelector('canvas');
        resizeProof.frames.push({alpha:canvas.getContext('2d').getImageData(canvas.width/2,canvas.height/2,1,1).data[3],
          status:resizeHost.renderStatus,zoom:resizeHost.zoom});
      });
      resizeHost.showPage({width:1000,height:1400},()=>{
        resizeProof.renders++;
        const image=new OffscreenCanvas(100,140),ctx=image.getContext('2d');
        ctx.fillStyle='#f5f5f5';ctx.fillRect(0,0,100,140);return {image};
      },{opening:true});
    });
    await page.waitForFunction(()=>resizeHost.isCurrentViewReady);
    const original=await page.evaluate(()=>({...resizeProof,frames:[]}));
    await page.evaluate(()=>{resizeProof.frames=[];});
    for(const width of [801,802,803,804,805]){
      await page.evaluate(width=>resizeOwner.setSize(width,600),width);
      await expect.poll(()=>page.evaluate(()=>resizeHost.viewport.viewportSize.width)).toBe(width);
      // A slow resize used to launch another native render on each step.
      await page.waitForTimeout(120);
    }
    const proof=await page.evaluate(()=>resizeProof);
    assert.ok(proof.frames.length>=5);
    assert.ok(proof.frames.every(f=>f.alpha===255),'canvas must already contain the accepted paper during resize notification: '+JSON.stringify({original,proof}));
    assert.ok(proof.frames.every(f=>f.status==='ready'&&f.zoom===1));
    assert.equal(proof.renders,original.renders,'a different window size must not decode the same page again');
    assert.equal(proof.starts,original.starts);
    await page.waitForTimeout(300);
    assert.deepEqual(await page.evaluate(()=>resizeProof),proof,'no render/resize loop after the window stops');
    await page.evaluate(()=>resizeHost.setZoom(1.25));
    await page.waitForFunction(()=>resizeHost.isCurrentViewReady);
    assert.ok(await page.evaluate(()=>resizeProof.renders)>proof.renders,'changing percentage still requests a raster');
    await page.evaluate(()=>resizeOwner.destroy());
  });
});
