import assert from 'node:assert/strict';
import { preview } from 'vite';
import { chromium } from 'playwright-core';
import fs from 'node:fs';
import path from 'node:path';

const server = await preview({ configFile: false, preview: { host: '127.0.0.1', port: 4188, open: false } });
const browser = await chromium.launch({ channel: process.env.BROWSER_CHANNEL ?? 'msedge', headless: true });
const { version } = JSON.parse(fs.readFileSync(new URL('../package.json', import.meta.url), 'utf8'));
const errors = [];
try {
  // Start at the user's preferred default window size (896x676)
  const page = await browser.newPage({ viewport: { width: 896, height: 676 }, colorScheme: 'light' });
  page.setDefaultTimeout(12000);
  page.on('pageerror', (e) => {
    errors.push(e.message);
    console.error(e);
  });
  const out = 'logs/appearance-v2';
  fs.mkdirSync(out, { recursive: true });
  const shot = async (name) => {
    await page.waitForTimeout(480);
    await page.screenshot({ path: path.join(out, name + '.png') });
  };
  const button = (name) => page.getByRole('button', { name, exact: true });
  const click = (name) => button(name).click();

  await page.goto(server.resolvedUrls.local[0]);

  const root = page.locator('html');
  assert.equal(await root.getAttribute('data-surface'), 'glass');
  await page.getByText('v ' + version, { exact: true }).waitFor();
  assert.equal(await button('视频媒体').count(), 0, 'Categories should default to collapsed');
  await shot('default-896x676');

  // Verify completed file has quick "打开文件" button (Ubuntu-24.04.1-desktop-amd64.iso is non-media!)
  assert.ok((await button('打开文件').count()) >= 1, 'Completed tasks should expose quick open-file button');

  // Verify active icon changes across primary nav (no box background)
  await button('正在下载').click();
  await shot('nav-active-downloading');

  // Test shortest icon-only mode while categories are COLLAPSED: search hidden & categories hidden
  const handle = page.locator('[title="拖动调整侧边栏宽度"]');
  const box = await handle.boundingBox();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(80, box.y + box.height / 2, { steps: 6 });
  await page.mouse.up();
  assert.equal(await button('视频媒体').count(), 0, 'Collapsed categories must stay hidden in icon-only mode');
  assert.equal(await button('展开并搜索任务').count(), 0, 'Search must be hidden in icon-only mode');
  await shot('icon-only-collapsed');

  // Restore medium width (~155px) to verify free-only disk space display
  const boxM = await handle.boundingBox();
  await page.mouse.move(boxM.x + boxM.width / 2, boxM.y + boxM.height / 2);
  await page.mouse.down();
  await page.mouse.move(155, boxM.y + boxM.height / 2, { steps: 6 });
  await page.mouse.up();
  await shot('sidebar-medium-disk');

  // Restore default width (186px), expand categories, test active icons
  const boxW = await handle.boundingBox();
  await page.mouse.move(boxW.x + boxW.width / 2, boxW.y + boxW.height / 2);
  await page.mouse.down();
  await page.mouse.move(186, boxW.y + boxW.height / 2, { steps: 6 });
  await page.mouse.up();
  await button('全部任务').click();
  await button('分类').click();
  await button('音频图片').click();
  await shot('cat-audio-active');
  await button('压缩镜像').click();
  await shot('cat-archive-active');
  await button('BT 种子').click();
  await shot('cat-bt-active');

  // Shrink to icon-only while categories are OPEN -> category icons MUST show
  const boxO = await handle.boundingBox();
  await page.mouse.move(boxO.x + boxO.width / 2, boxO.y + boxO.height / 2);
  await page.mouse.down();
  await page.mouse.move(80, boxO.y + boxO.height / 2, { steps: 6 });
  await page.mouse.up();
  assert.equal(await button('视频媒体').count(), 1, 'Expanded categories should stay visible in icon-only mode');
  await shot('icon-only-expanded');

  // Restore default width for modals
  const boxR = await handle.boundingBox();
  await page.mouse.move(boxR.x + boxR.width / 2, boxR.y + boxR.height / 2);
  await page.mouse.down();
  await page.mouse.move(186, boxR.y + boxR.height / 2, { steps: 6 });
  await page.mouse.up();
  await button('全部任务').click();

  // Streamlined NewTaskModal: renamed button, no Settings/Cancel buttons, no standalone filename block, left-bottom Advanced
  await click('新增下载');
  const dlg = page.getByRole('dialog');
  assert.equal(await dlg.getByRole('button', { name: '设置', exact: true }).count(), 0);
  assert.equal(await dlg.getByRole('button', { name: '取消', exact: true }).count(), 0);
  assert.equal(await dlg.getByText('保存为文件名', { exact: true }).count(), 0);
  await dlg.getByRole('button', { name: '高级参数', exact: true }).waitFor();
  await shot('new-task-v2');
  await click('关闭弹窗');

  // Verify anime.js v5 hover rotation on Settings gear icon
  const settingsBtn = button('设置');
  await settingsBtn.hover();
  await page.waitForTimeout(260);
  const gearTransform = await settingsBtn.locator('span.will-change-transform').evaluate((el) => getComputedStyle(el).transform);
  assert.notEqual(gearTransform, 'none', 'Hovering 设置 should trigger anime.js rotation transform');
  await page.mouse.move(0, 0);

  // Verify theme toggle uses hollow Lucide Moon/Sun SVG
  const themeSvgCount = await button('切换主题').locator('svg.lucide').count();
  assert.equal(themeSvgCount, 1, 'Theme toggle should render hollow Lucide Sun/Moon icon');

  // Settings: General ("每次询问"), verify changing closeBehavior sticks and doesn't snap back!
  await click('设置');
  const closeDlg = page.getByRole('dialog');
  await closeDlg.getByText('每次询问', { exact: true }).waitFor();
  await closeDlg.getByText('每次询问', { exact: true }).click();
  await page.getByRole('option', { name: '最小化到托盘' }).click();
  await page.waitForTimeout(550);
  assert.equal(await closeDlg.getByText('最小化到托盘', { exact: true }).count(), 1, 'closeBehavior should stick as 最小化到托盘');
  await closeDlg.getByText('最小化到托盘', { exact: true }).click();
  await page.getByRole('option', { name: '结束软件' }).click();
  await page.waitForTimeout(550);
  assert.equal(await closeDlg.getByText('结束软件', { exact: true }).count(), 1, 'closeBehavior should stick as 结束软件');
  assert.ok((await closeDlg.innerText()).includes('开机自动启动并静默到托盘'), 'Should show silent autostart switch');
  await shot('settings-general-v2');

  await click('浏览器接管');
  const browserDlg = page.getByRole('dialog');
  const browserText = await browserDlg.innerText();
  assert.ok(!browserText.includes('MCP'), 'Browser takeover should not reference MCP');
  assert.ok(!browserText.includes('接口与自动化'), 'Browser takeover should not link to AI/API tab');
  assert.ok(browserText.includes('取消下载后 5 分钟内不捕获同一网站'), 'Should show cancel cooldown switch');
  assert.ok(!browserText.includes('Brave Browser'), 'Should only keep Chrome, Edge, Firefox');
  assert.equal(await browserDlg.getByRole('button', { name: /安装 Edge 插件/ }).isDisabled(), true, 'Edge store button should be disabled until approved');
  assert.equal(await browserDlg.getByRole('button', { name: /安装 Firefox 插件/ }).isDisabled(), true, 'Firefox store button should be disabled until approved');
  const chromeBtn = browserDlg.getByRole('button', { name: /安装 Chrome 插件/ });
  assert.equal(await chromeBtn.isDisabled(), true, 'Chrome store button should be disabled');
  assert.ok((await chromeBtn.innerText()).includes('请手动添加'), 'Chrome store button should prompt manual install');
  assert.ok(await browserDlg.getByRole('button', { name: '复制 Edge 扩展页地址' }).count() === 1);
  assert.ok(await browserDlg.getByRole('button', { name: '复制 Chrome 扩展页地址' }).count() === 1);
  await shot('settings-browser-v2');

  await click('关于');
  const aboutText = await page.getByRole('dialog').innerText();
  assert.ok(aboutText.includes('功能用途') && aboutText.includes('免责声明'), 'About tab should show purpose and disclaimer');
  await shot('settings-about-v2');

  await click('悬浮窗');
  await shot('orb-style-bar');
  await page.getByText('圆形鱼缸', { exact: true }).click();
  await shot('orb-style-circle');
  const tbCard = page.getByRole('dialog').getByRole('button', { name: /任务栏兼容/ });
  assert.equal(await tbCard.isDisabled(), true, 'Taskbar embed card should be disabled');
  assert.ok((await tbCard.innerText()).includes('敬请期待'), 'Taskbar embed card should show 敬请期待');
  await click('关闭设置');

  // Dark mode check on main view
  await button('切换主题').click();
  await shot('main-dark-v2');

  assert.deepEqual(errors, []);
  console.log('UI v2 smoke passed');
} finally {
  await browser.close();
  await server.close();
}
