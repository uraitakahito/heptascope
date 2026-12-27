// 設定の画面と自動の読み直しの間（docs/src/ui.md の「設定」）。歯車で開く設定の画面で選んだ間は、このブラウザの localStorage
// （heptascope-refresh）に覚え、開き直しても効く。URL には書かない。localStorage が使えない時も、覚えずに起きる。
// 画面は canvas 1 枚なので、歯車と間の button は、画面が data- の欄に書く中心（data-gear-at・data-refresh-at）で押す。
import { type Page, expect, test } from '@playwright/test';
import { body, collectProblems, openReady } from './helpers';

/** data- の欄の `x,y`（`;` でつないだ物なら k 番目）。 */
async function at(page: Page, name: string, k = 0): Promise<{ x: number; y: number }> {
  const text = (await body(page).getAttribute(name)) ?? '';
  expect(text, name).toMatch(/^\d+(\.\d+)?,\d+(\.\d+)?(;\d+(\.\d+)?,\d+(\.\d+)?)*$/);
  const [x, y] = text.split(';')[k].split(',').map(Number);
  return { x, y };
}

/** 間の button の順（Refresh::ALL）。 */
const REFRESH = ['off', '5', '10', '30', '60'];

test('初めは 10 分で、設定の画面で 30 分を選ぶと覚え、読み込み直しても 30 分。URL には書かない', async ({ page }) => {
  const problems = collectProblems(page);
  await openReady(page);
  await expect(body(page)).toHaveAttribute('data-refresh', '10');
  await expect(body(page)).toHaveAttribute('data-settings', 'shut');
  const gear = await at(page, 'data-gear-at');
  await page.mouse.click(gear.x, gear.y);
  await expect(body(page)).toHaveAttribute('data-settings', 'open');
  const thirty = await at(page, 'data-refresh-at', REFRESH.indexOf('30'));
  await page.mouse.click(thirty.x, thirty.y);
  await expect(body(page)).toHaveAttribute('data-refresh', '30');
  await expect.poll(() => page.evaluate(() => localStorage.getItem('heptascope-refresh'))).toBe('30');
  await page.keyboard.press('Escape');
  await expect(body(page)).toHaveAttribute('data-settings', 'shut');
  await page.reload();
  await expect(body(page)).toHaveAttribute('data-state', 'ready');
  await expect(body(page)).toHaveAttribute('data-refresh', '30');
  expect(new URL(page.url()).hash).toBe('');
  expect(problems).toEqual([]);
});

test('覚えた「止める」で開く。知らない値は読み捨てて 10 分', async ({ page }) => {
  await openReady(page);
  await page.evaluate(() => localStorage.setItem('heptascope-refresh', 'off'));
  await page.reload();
  await expect(body(page)).toHaveAttribute('data-state', 'ready');
  await expect(body(page)).toHaveAttribute('data-refresh', 'off');
  await page.evaluate(() => localStorage.setItem('heptascope-refresh', '15'));
  await page.reload();
  await expect(body(page)).toHaveAttribute('data-state', 'ready');
  await expect(body(page)).toHaveAttribute('data-refresh', '10');
});

test.describe('localStorage が使えない（触るだけで断られる）', () => {
  test.use({ locale: 'ja-JP' });

  test('覚えずに起き、10 分・ブラウザの言語で開き、例外を出さない', async ({ page }) => {
    const problems = collectProblems(page);
    await page.addInitScript(() => {
      Object.defineProperty(window, 'localStorage', {
        configurable: true,
        get() {
          throw new DOMException('denied', 'SecurityError');
        },
      });
    });
    await openReady(page);
    await expect(body(page)).toHaveAttribute('data-refresh', '10');
    await expect(body(page)).toHaveAttribute('data-lang', 'ja');
    // 選んでも、覚えられないだけで、画面は止まらない。
    const gear = await at(page, 'data-gear-at');
    await page.mouse.click(gear.x, gear.y);
    const five = await at(page, 'data-refresh-at', REFRESH.indexOf('5'));
    await page.mouse.click(five.x, five.y);
    await expect(body(page)).toHaveAttribute('data-refresh', '5');
    expect(problems).toEqual([]);
  });
});
