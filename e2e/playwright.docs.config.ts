// 本（docs/book）の試験の設定。先に ci/docs-build.sh で本を作っておく。作った本を、そのまま 127.0.0.1 で配って見る。
//   HEPTASCOPE_E2E_DOCS_PORT  配る port（既定 18804）
//   HEPTASCOPE_E2E_CHANNEL    この環境に入っているブラウザを使う時の名（chrome など）。無ければ Playwright の Chromium
import { defineConfig } from '@playwright/test';

const port = Number(process.env.HEPTASCOPE_E2E_DOCS_PORT ?? 18804);

export default defineConfig({
  testDir: 'docs-tests',
  // やり直さない（時々落ちる試験を隠さない）。
  retries: 0,
  forbidOnly: !!process.env.CI,
  outputDir: 'test-results/docs',
  reporter: process.env.CI ? [['list'], ['html', { open: 'never', outputFolder: 'playwright-report/docs' }]] : 'list',
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    channel: process.env.HEPTASCOPE_E2E_CHANNEL,
    timezoneId: 'Asia/Tokyo',
    locale: 'ja-JP',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  webServer: {
    command: `python3 -m http.server ${port} --bind 127.0.0.1 --directory ../docs/book`,
    url: `http://127.0.0.1:${port}/index.html`,
    reuseExistingServer: false,
  },
});
