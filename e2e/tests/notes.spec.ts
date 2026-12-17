// 値の解説（列の valueNotes）。解説の字と link は、データソースの frame が列に書く。heptascope は解説の file を持たず、画面も外の
// site を読まない。相手は、使用量の表の列 agent に解説を持つ見本（e2e/frame-stub.mjs のパス /records-configured）を読む
// heptascope（playwright.config.ts の 3 つ目の heptascope）。解説の字は canvas の中なので、字の確かめは crates/app/tests/screen.rs。
import { expect, test } from '@playwright/test';
import { CONFIGURED, body, collectProblems, openReady } from './helpers';

test('解説を持つ点を選んでも、画面は自分のサーバーのほかを読まない', async ({ page }) => {
  const problems = collectProblems(page);
  const outside: string[] = [];
  page.on('request', (r) => {
    if (/^https?:/.test(r.url()) && new URL(r.url()).origin !== CONFIGURED) outside.push(r.url());
  });
  const answer = page.waitForResponse((r) => new URL(r.url()).pathname === '/api/frame');
  await openReady(page, `${CONFIGURED}/#view=space`);
  // server は、frame の解説をそのまま画面に渡す。
  const { fields } = await (await answer).json();
  const notes = fields.find((f: { name: string }) => f.name === 'agent').valueNotes;
  expect(notes.items.Explore.url).toBe('https://docs.example/names/#explore');

  // 点を選ぶ（右の盤に、値の解説と link が出る。写しで見る）。
  const probe = await body(page).getAttribute('data-probe');
  expect(probe).toMatch(/^\d+(\.\d+)?,\d+(\.\d+)?$/);
  const [x, y] = probe!.split(',').map(Number);
  await page.mouse.click(x, y);
  await expect(body(page)).not.toHaveAttribute('data-selected', '');
  await page.mouse.move(x, y);
  await test.info().attach('notes-space-chosen', { body: await page.screenshot(), contentType: 'image/png' });

  expect(outside).toEqual([]);
  expect(problems).toEqual([]);
});

test('入口の CSP の connect-src は自分のサーバーだけで、前の設定の口 /api/config は無い', async ({ request }) => {
  const csp = (await request.get(`${CONFIGURED}/`)).headers()['content-security-policy'];
  expect(csp).toContain("connect-src 'self';");
  expect((await request.get(`${CONFIGURED}/api/config`)).status()).toBe(404);
});
