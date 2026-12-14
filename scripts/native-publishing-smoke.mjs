// Actual Tauri/WebView2 integration using only a generated synthetic book and isolated process data.
// Complete all cargo/Tauri relinks before this script. --release selects the standalone optimized binary.
// All three sessions use one fresh isolated profile and embedded standalone assets.
import {chromium,expect} from '@playwright/test';import {spawn,execFile} from 'node:child_process';import {readFile,writeFile,mkdir,mkdtemp,stat} from 'node:fs/promises';import {resolve,join,sep} from 'node:path';import {fileURLToPath} from 'node:url';import {tmpdir} from 'node:os';import {createServer} from 'node:net';import assert from 'node:assert/strict';
const root=fileURLToPath(new URL('../',import.meta.url));const args=process.argv.slice(2);const profile=args.includes('--release')?'release':'debug';const positional=args.filter(x=>x!=='--release');if(positional.length>1)throw Error('Usage: native-publishing-smoke.mjs [--release] [external-evidence-directory]');const evidence=positional[0]?resolve(positional[0]):await mkdtemp(join(tmpdir(),'gjoa-native-evidence-'));if(evidence===resolve(root)||evidence.startsWith(resolve(root)+sep))throw Error('Evidence must be outside checkout');await mkdir(evidence,{recursive:true});const data=await mkdtemp(join(evidence,'profile-'));const exe=resolve(root,'src-tauri/target/'+profile+'/GjøaReader.exe');await stat(exe);const config=JSON.parse(await readFile(join(root,'src-tauri/tauri.conf.json'),'utf8'));assert.equal(config.identifier,'local.gjoa.reader');assert.equal(config.mainBinaryName,'GjøaReader');assert.equal(exe.slice(exe.lastIndexOf(sep)+1),'GjøaReader.exe');assert.ok(exe.startsWith(resolve(root,'src-tauri/target')+sep));
const portServer=createServer();await new Promise(r=>portServer.listen(0,'127.0.0.1',r));const port=portServer.address().port;await new Promise(r=>portServer.close(r));
let child,browser,page;const errors=[],sessions=[],results=[];const pause=ms=>new Promise(r=>setTimeout(r,ms));
async function launch(){let stderr='';child=spawn(exe,[],{cwd:root,windowsHide:true,env:{...process.env,READER_TEST_DATA_DIR:data,WEBVIEW2_USER_DATA_FOLDER:join(data,'webview-profile'),WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-port='+port},stdio:['ignore','ignore','pipe']});child.stderr.on('data',b=>stderr+=b);const pid=child.pid;child.on('exit',()=>writeFile(join(evidence,'native-'+pid+'.log'),stderr).catch(()=>{}));child.on('error',e=>errors.push(String(e)));sessions.push({pid:child.pid});for(let i=0;i<160;i++){if(child.exitCode!==null)throw Error('Native process exited: '+stderr);try{browser=await chromium.connectOverCDP('http://127.0.0.1:'+port,{timeout:500});break;}catch{await pause(250);}}assert.ok(browser,'WebView2 CDP unavailable: '+stderr);page=browser.contexts()[0].pages()[0];page.on('pageerror',e=>errors.push(String(e)));await page.waitForFunction(()=>!!window.__TAURI__?.core,{timeout:30000});await page.locator('[data-dui-control-id=readingStatusbar]').waitFor({timeout:30000});sessions.at(-1).url=page.url();sessions.at(-1).documentTitle=await page.title();assert.ok(sessions.at(-1).documentTitle.includes(config.productName),'Document title must use the configured product name');const nativeTitle=await new Promise((resolve,reject)=>execFile('powershell.exe',['-NoProfile','-Command','[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); (Get-Process -Id '+child.pid+').MainWindowTitle'],{windowsHide:true,encoding:'utf8'},(error,stdout)=>error?reject(error):resolve(stdout.trim())));sessions.at(-1).nativeWindowTitle=nativeTitle;assert.ok(nativeTitle.includes(config.productName),'Native title must use the configured product name');const runtimeURL=new URL(page.url());assert.ok(runtimeURL.hostname==='tauri.localhost'||(runtimeURL.protocol==='tauri:'&&runtimeURL.hostname==='localhost'),'Expected embedded standalone assets, not a development server');await writeFile(join(evidence,'native-'+child.pid+'.log'),stderr);return page;}
async function stop(){if(!child)return;await new Promise((done,fail)=>execFile('powershell.exe',['-NoProfile','-Command','(Get-Process -Id '+child.pid+').CloseMainWindow()'],{windowsHide:true},e=>e?fail(e):done()));for(let i=0;i<120&&child.exitCode===null;i++)await pause(100);if(child.exitCode===null){child.kill();throw Error('Native app did not close normally');}await browser?.close().catch(()=>{});browser=null;child=null;}
const control=name=>page.locator('[data-dui-control-id="'+name+'"]');const invoke=(name,args={})=>page.evaluate(({name,args})=>window.__TAURI__.core.invoke(name,args),{name,args});async function ready(){await expect(control('readerViewHost')).toHaveAttribute('data-render-status','ready',{timeout:120000});}
try{
 await launch();
 assert.equal((await invoke('list_library')).items.length,0);
 const setup=page.getByRole('dialog',{name:'Choose your book pages',exact:true});
 await expect(setup).toBeVisible();
 await expect(page.locator('.reader-import-empty')).toHaveCount(0);
 await page.screenshot({path:join(evidence,'first-launch-computer.png')});
 await setup.getByRole('combobox',{name:'Page format',exact:true}).selectOption({label:'Phone — narrow, centered images'});
 await setup.getByRole('spinbutton',{name:'Text size',exact:true}).fill('25');
 await page.screenshot({path:join(evidence,'first-launch-phone.png')});
 await setup.getByRole('button',{name:'Continue',exact:true}).click();
 await expect(setup).toHaveCount(0);
 const settings=await invoke('read_settings');
 const chosen={formFactor:'phone',width:360,height:720,fontSize:25};
 assert.deepEqual(settings.publishingProfile,chosen);
 await expect(page.locator('.reader-import-empty')).toHaveCount(1);
 await stop();await launch();
 await expect(page.locator('.reader-import-empty')).toHaveCount(1);
 await expect(page.getByRole('dialog',{name:'Choose your book pages',exact:true})).toHaveCount(0);
 assert.deepEqual((await invoke('read_settings')).publishingProfile,chosen);
 const xml='<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0"><description><title-info><book-title>Publishing profile smoke</book-title></title-info></description><body><section><title><p>A stable little book</p></title>'+Array.from({length:36},(_,i)=>'<p>Paragraph '+i+': This generated book tests narrow pages and larger Literata letters. Its pages stay the same after closing and reopening the reader. All text belongs to this synthetic fixture.</p>').join('')+'</section></body></FictionBook>';
 const source=join(evidence,'publishing-profile-smoke.fb2');await writeFile(source,xml);
 await control('import').click();await page.locator('input[type=file]').setInputFiles(source);
 await expect(page.locator('.dui-file-upload__row[data-status=uploaded]')).toHaveCount(1,{timeout:240000});
 await page.getByRole('dialog').getByRole('contentinfo').getByRole('button',{name:'Close',exact:true}).click();
 const item=(await invoke('list_library')).items[0];assert.ok(item.pageCount>2);
 await page.locator('[data-library-id="book:'+item.id+'"]').first().dblclick();await ready();
 let info=await invoke('get_document_info');assert.equal(info.initialPage.width,360);assert.equal(info.initialPage.height,720);
 const manifestPath=join(data,'library','editions',item.editionId,'manifest.json');
 const manifestBytes=await readFile(manifestPath);const manifest=JSON.parse(manifestBytes);
 assert.deepEqual(manifest.publishingProfile,chosen);assert.equal(manifest.publisherVersion,31);
 assert.ok(manifest.pages.every(p=>p.width===360&&p.height===720));
 const number=page.getByRole('textbox',{name:'Page number',exact:true});await number.fill('2');await number.press('Enter');await ready();
 async function hashPage(documentId){return page.evaluate(async id=>{
   const pixels=await __TAURI__.core.invoke('render_page',{documentId:id,pageIndex:1,targetWidth:360,targetHeight:720,appearance:'original'});
   const digest=await crypto.subtle.digest('SHA-256',pixels instanceof ArrayBuffer?pixels:new Uint8Array(pixels));
   return [...new Uint8Array(digest)].map(b=>b.toString(16).padStart(2,'0')).join('');
 },documentId);}
 const before=await hashPage(info.documentId);await page.screenshot({path:join(evidence,'phone-edition.png')});
 await control('single').click();await ready();await control('annotations').click();await control('annotationTab').click();await control('annotation-line').click();// Raster readiness precedes asynchronous annotation hydration. Wait for editable
 // annotation state before a real pointer stroke; never draw into a view-only layer.
 const painter=control('pageAnnotations-1');await expect(painter).toHaveAttribute('data-mode','edit');await expect(painter).toHaveAttribute('data-tool','line');
 const hit=painter.locator('.dui-painter__hit');await hit.waitFor();
 await hit.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));const points=await hit.evaluate(el=>[new DOMPoint(80,100),new DOMPoint(300,100)].map(p=>{const t=p.matrixTransform(el.getScreenCTM());return{x:t.x,y:t.y}}));const hitTest=await hit.evaluate((el,point)=>{const target=document.elementFromPoint(point.x,point.y);return target===el||el.contains(target);},points[0]);assert.equal(hitTest,true,'Stroke must begin on the editable annotation hit surface');results.push({name:'annotation-input-ready',mode:'edit',tool:'line',hitTest});await page.mouse.move(points[0].x,points[0].y);await page.mouse.down();await page.mouse.move(points[1].x,points[1].y,{steps:5});await page.mouse.up();await expect(page.locator('[data-painter-object]')).toHaveCount(1);await expect.poll(async()=>(await invoke('read_page_annotations',{documentId:info.documentId,pageIndex:1})).document?.objects?.length).toBe(1);const annotation=await invoke('read_page_annotations',{documentId:info.documentId,pageIndex:1});const savedAnnotation=annotation.document;assert.equal(savedAnnotation.kind,'DenseUI.Painter');assert.equal(savedAnnotation.version,1);assert.equal(savedAnnotation.objects[0].type,'line');results.push({name:'native-annotation-save',objects:1,kind:savedAnnotation.kind,version:savedAnnotation.version,type:savedAnnotation.objects[0].type});await page.screenshot({path:join(evidence,'native-single.png')});
 assert.equal(savedAnnotation.width,360);assert.equal(savedAnnotation.height,720);

 await expect.poll(async()=>(await invoke('list_library')).items[0].pageIndex).toBe(1);
 await stop();await launch();await ready();
 info=await invoke('get_document_info');assert.equal(info.initialPageIndex,1);assert.equal(info.initialPage.width,360);assert.equal(info.initialPage.height,720);
 await expect(page.locator('[data-painter-object]')).toHaveCount(1);
 assert.deepEqual((await invoke('read_page_annotations',{documentId:info.documentId,pageIndex:1})).document,savedAnnotation);
 assert.equal(await hashPage(info.documentId),before);assert.deepEqual(await readFile(manifestPath),manifestBytes);
 assert.deepEqual((await invoke('read_settings')).publishingProfile,chosen);
 assert.deepEqual(errors,[]);await stop();
 const result={success:true,profile,executable:exe,evidence,isolatedData:data,sessions,chosen,pageCount:item.pageCount,emptyRestartSkipsSetup:true,resumedPage:2,manifestUnchanged:true,annotationRestored:true,annotationGeometry:[savedAnnotation.width,savedAnnotation.height],rasterHash:before,errors};
 await writeFile(join(evidence,'native-result.json'),JSON.stringify(result,null,2));console.log(JSON.stringify(result,null,2));
}catch(error){if(page)await page.screenshot({path:join(evidence,'failure.png')}).catch(()=>{});throw error;}
finally{await browser?.close().catch(()=>{});if(child&&child.exitCode===null)child.kill();}
