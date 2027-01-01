// 空間の描く速さの板（docs/src/ui.md の「描く速さの板」）。数え方は crates/app/src/meter.rs の試験が、出し方と字は
// crates/app/tests/screen.rs が見る。ここでは、ブラウザで本当に数え、止まると「止まっている」に替わり、GPU の長さの道が
// WebGPU と WebGL2 で分かれるかを見る（数の大きさは、流す環境の速さで替わるので見ない）。
import type { Page } from '@playwright/test';
import { body, collectProblems, openReady, test, expect } from './helpers';

type Watched = { fpsSeen: string[]; fpsLast: number };

/** `data-fps` が書き替わるたびに、その値と時刻を控える（引いている間の値を、引き終えた後に読む）。 */
async function watchFps(page: Page): Promise<() => Promise<string[]>> {
  await page.evaluate(() => {
    const watched = window as unknown as Watched;
    watched.fpsSeen = [];
    watched.fpsLast = performance.now();
    new MutationObserver(() => {
      watched.fpsSeen.push(document.body.dataset.fps ?? '');
      watched.fpsLast = performance.now();
    }).observe(document.body, { attributes: true, attributeFilter: ['data-fps'] });
  });
  return () => page.evaluate(() => (window as unknown as Watched).fpsSeen);
}

/** `data-fps` が idle で、`ms` ミリ秒の間、書き替わっていないか（`watchFps` の後に読む）。 */
function quietIdle(page: Page, ms: number): Promise<boolean> {
  return page.evaluate(
    (ms) => document.body.dataset.fps === 'idle' && performance.now() - (window as unknown as Watched).fpsLast >= ms,
    ms,
  );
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
  // 離した後、idle のまま 1 秒、data-fps が替わらなくなるまで待つ。遅い環境（CI の runner の、GPU を持たない描き）では、
  // 続けて描いている間にも 1 枚に 0.25 秒より長くかかることがあり、その枚で板は idle を書く（前の枚から 0.25 秒より長く
  // 空いたので、決まりどおり止まっているとみなす）。続く枚がまた数を書き、0.3 秒後の 1 枚で idle に戻る。初めの idle で
  // 2 秒を見始めると、その数で落ちた（2027-01-01 の main の CI。idle・13.6・idle。HEPTASCOPE-21）。板が描き続けるなら、
  // 数を書き続けるので、ここで待ちが切れて落ちる。
  await expect
    .poll(() => quietIdle(page, 1_000), { message: '離した後、idle のまま 1 秒替わらない', timeout: 60_000 })
    .toBe(true);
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
