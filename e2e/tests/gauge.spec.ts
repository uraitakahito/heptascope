// 空間の描く速さの板（docs/src/ui.md の「描く速さの板」）。数え方は crates/app/src/meter.rs の試験が、出し方と字は
// crates/app/tests/screen.rs が見る。ここでは、ブラウザで本当に数え、止まると「止まっている」に替わり、GPU の長さの道が
// WebGPU と WebGL2 で分かれるかを見る（数の大きさは、流す環境の速さで替わるので見ない）。
import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import { body, collectProblems, openReady } from './helpers';

/** `data-fps` が書き替わるたびに、その値を控える（引いている間の値を、引き終えた後に読む）。 */
async function watchFps(page: Page): Promise<() => Promise<string[]>> {
  await page.evaluate(() => {
    const seen: string[] = [];
    (window as unknown as { fpsSeen: string[] }).fpsSeen = seen;
    new MutationObserver(() => seen.push(document.body.dataset.fps ?? '')).observe(document.body, {
      attributes: true,
      attributeFilter: ['data-fps'],
    });
  });
  return () => page.evaluate(() => (window as unknown as { fpsSeen: string[] }).fpsSeen);
}

/** 空間の真ん中から右へ、ゆっくり引いて回す（続けて描かせる）。 */
async function rotate(page: Page): Promise<void> {
  const box = (await page.locator('canvas').boundingBox())!;
  const from = { x: box.x + box.width * 0.45, y: box.y + box.height * 0.5 };
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  for (let k = 1; k <= 40; k++) {
    await page.mouse.move(from.x + 4 * k, from.y + k);
    await page.waitForTimeout(16);
  }
  await page.mouse.up();
}

test('#fps=1 で開くと、回す間は fps の数を書き、止まると idle に替わり、描き続けない（console の誤りと CSP の違反は 0）', async ({ page }) => {
  const problems = collectProblems(page);
  await openReady(page, '/#view=space&fps=1');
  await expect(body(page)).toHaveAttribute('data-renderer', 'gpu');
  // 開いた後の描き（読んだ後の重ね）が止まれば、止まっている。
  await expect(body(page)).toHaveAttribute('data-fps', 'idle', { timeout: 60_000 });
  const seen = await watchFps(page);
  await rotate(page);
  await expect(body(page)).toHaveAttribute('data-fps', 'idle', { timeout: 60_000 });
  const values = await seen();
  expect(values.some((v) => /^\d+\.\d$/.test(v)), `回す間の data-fps: ${values.join(' ')}`).toBe(true);
  // 止まった後は、板のために描き続けない: 2 秒の間、data-fps は idle のまま（描けば数が出る）。
  const after = await seen();
  await page.waitForTimeout(2_000);
  expect((await seen()).slice(after.length)).toEqual([]);
  expect(problems).toEqual([]);
});

test('GPU の長さは、WebGPU で時刻を書く問いを持てば数、持たなければ none', async ({ page }) => {
  const problems = collectProblems(page);
  await openReady(page, '/#view=space&fps=1');
  const clocked = await page.evaluate(async () => {
    const gpu = (navigator as unknown as { gpu?: { requestAdapter(): Promise<{ features: Set<string> } | null> } }).gpu;
    const adapter = await gpu?.requestAdapter();
    return adapter?.features.has('timestamp-query') ?? false;
  });
  await rotate(page);
  await expect(body(page)).toHaveAttribute('data-gpu-ms', clocked ? /^\d+\.\d\d$/ : 'none', { timeout: 60_000 });
  expect(problems).toEqual([]);
});

test('WebGL2 では、GPU の長さは none で、板を閉じると data-fps も data-gpu-ms も空', async ({ page }) => {
  const problems = collectProblems(page);
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
  });
  await openReady(page, '/#view=space&fps=1');
  await expect(body(page)).toHaveAttribute('data-gpu-ms', 'none');
  await expect(body(page)).toHaveAttribute('data-fps', /^(idle|\d+\.\d)$/);
  await page.locator('canvas').click({ position: { x: 4, y: 4 } });
  await page.keyboard.press('f');
  await expect(body(page)).toHaveAttribute('data-fps', '');
  await expect(body(page)).toHaveAttribute('data-gpu-ms', '');
  expect(problems).toEqual([]);
});
