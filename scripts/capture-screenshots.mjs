import { preview } from 'vite';
import { chromium } from 'playwright-core';
import fs from 'node:fs';
import path from 'node:path';

const server = await preview({ configFile: false, preview: { host: '127.0.0.1', port: 4192, open: false } });
const browser = await chromium.launch({ channel: process.env.BROWSER_CHANNEL ?? 'msedge', headless: true });
const { version } = JSON.parse(fs.readFileSync(new URL('../package.json', import.meta.url), 'utf8'));

try {
  const out = path.resolve('docs/screenshots');
  fs.mkdirSync(out, { recursive: true });

  const page = await browser.newPage({
    viewport: { width: 960, height: 680 },
    deviceScaleFactor: 2,
    colorScheme: 'light',
    reducedMotion: 'reduce',
  });
  page.setDefaultTimeout(12000);

  const shot = async (name) => {
    await page.waitForTimeout(550);
    await page.screenshot({ path: path.join(out, `${name}.png`) });
    console.log(`Captured docs/screenshots/${name}.png`);
  };

  await page.goto(server.resolvedUrls.local[0]);
  await page.getByText('v ' + version, { exact: true }).waitFor();

  // 1. Light mode main window
  await shot('main-light');

  // 2. New Download modal
  await page.getByRole('button', { name: '新增下载', exact: true }).click();
  await page.getByRole('dialog').waitFor();
  await shot('new-task');
  await page.getByRole('button', { name: '关闭弹窗', exact: true }).click();

  // 3. Settings -> Floating Orb (circle fishbowl preview)
  await page.getByRole('button', { name: '设置', exact: true }).click();
  await page.getByRole('button', { name: '悬浮窗', exact: true }).click();
  await page.getByText('圆形鱼缸', { exact: true }).click();
  await shot('settings-orb');

  // 4. Settings -> Browser takeover
  await page.getByRole('button', { name: '浏览器接管', exact: true }).click();
  await shot('settings-browser');

  // 5. Settings -> About
  await page.getByRole('button', { name: '关于', exact: true }).click();
  await shot('settings-about');
  await page.getByRole('button', { name: '关闭设置', exact: true }).click();

  // 6. Dark mode main window
  await page.getByRole('button', { name: '切换主题', exact: true }).click();
  await shot('main-dark');
} finally {
  await browser.close();
  await server.close();
}
