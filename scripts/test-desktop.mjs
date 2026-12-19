// Windows integration test. Only attach to the WebView2 profile created for this run.
import { chromium } from 'playwright-core';
import { spawn, spawnSync } from 'node:child_process';
import { DatabaseSync } from 'node:sqlite';
import { once } from 'node:events';
import { setTimeout as delay } from 'node:timers/promises';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { mkdirSync, mkdtempSync, existsSync, readFileSync, rmSync } from 'node:fs';
import assert from 'node:assert/strict';

const directory = resolve(process.argv[2]);
const exe = join(directory, process.argv[3] ?? 'Veloce.exe');
const cli = join(directory, 'veloce-cli.exe');
assert.ok(existsSync(exe) && existsSync(cli));
const logDir = fileURLToPath(new URL('../logs/', import.meta.url));
mkdirSync(logDir, {recursive:true});
const scratch = mkdtempSync(join(logDir, 'veloce-ui-'));
const env = { ...process.env, VELOCE_DATA_DIR: scratch, RUST_LOG:'warn' };
const database = join(scratch, 'veloce.db');

async function session(n) {
  const profile = join(scratch,'webview-' + n);
  const child = spawn(exe, [], { windowsHide:true, stdio:'ignore', env:{
    ...env, WEBVIEW2_USER_DATA_FOLDER:profile,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-port=0 --remote-debugging-address=127.0.0.1'
  }});
  const exited = once(child,'exit');
  let browser;
  try {
    for (let i=0; i<200 && child.exitCode === null; i++) {
      await delay(150);
      const active = [join(profile,'EBWebView','DevToolsActivePort'), join(profile,'DevToolsActivePort')].find(existsSync);
      if (!active) continue;
      const [port, endpoint] = readFileSync(active,'utf8').trim().split(/\r?\n/);
      if (!/^\d+$/.test(port) || !endpoint?.startsWith('/devtools/browser/')) continue;
      browser = await chromium.connectOverCDP('ws://127.0.0.1:' + port + endpoint, {timeout:10000});
      break;
    }
    assert.ok(browser, 'No isolated WebView2 test session');
    const context=browser.contexts()[0];
    const page=context.pages()[0] ?? await context.waitForEvent('page',{timeout:10000});
    page.setDefaultTimeout(15000);
    const button=name=>page.getByRole('button',{name,exact:true});
    await button('设置').waitFor();
    await page.getByText('v0.1.1',{exact:true}).waitFor();
    assert.match(page.url(), /^https?:\/\/tauri\.localhost/);
    if (n===1) {
      await button('设置').click();
      await button('外观主题').click();
      await button('靛紫').click();
      await button('宽松').click();
      await button('毛玻璃').click();
      await button('保存更改').click();
      await page.getByText('设置已保存',{exact:true}).waitFor();
      await button('关闭通知').click();
      await page.locator('[data-sonner-toast]').waitFor({state:'detached'});
      await button('关闭设置').click();
    }
    await page.waitForFunction(()=>document.documentElement.dataset.accent==='indigo');
    const html=page.locator('html');
    assert.equal(await html.getAttribute('data-density'),'relaxed');
    assert.equal(await html.getAttribute('data-surface'),'glass');
    console.log('Native WebView2 settings session',n,'OK');
    await button('关闭').click({timeout:5000}).catch(()=>{});
    await Promise.race([exited,delay(2500)]);
  } finally {
    if (browser) await browser.close().catch(()=>{});
    if (child.exitCode===null) child.kill();
    await exited;
  }
}

try {
  // Initialize the schema without creating a real download.
  const init=spawnSync(cli,['download','invalid'],{env,windowsHide:true,timeout:20000});
  assert.ok(existsSync(database), init.stderr?.toString());
  const db=new DatabaseSync(database);
  const prefs=JSON.parse(db.prepare("SELECT value_json FROM preferences WHERE key='app_preferences'").get().value_json);
  prefs.clipboardMonitor=false;
  prefs.api.enabled=false;
  prefs.closeBehavior='exit';
  prefs.toastProgressEnabled=false;
  db.prepare("UPDATE preferences SET value_json=? WHERE key='app_preferences'").run(JSON.stringify(prefs));
  db.close();
  await session(1);
  await session(2);
} finally {
  // WebView2 can flush the profile after the parent process exits.
  await delay(5000);
  assert.ok(scratch.startsWith(join(logDir,'veloce-ui-')));
  for (let attempt=0; ; attempt++) {
    try {
      rmSync(scratch,{recursive:true,force:true});
      break;
    } catch (err) {
      if (attempt === 10 || !['EPERM','EBUSY','ENOTEMPTY'].includes(err.code)) throw err;
      await delay(1000);
    }
  }
}
