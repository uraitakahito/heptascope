// 空間の点の、光を計算する描き方（docs/src/ui.md の URL の引数 `draw`）。作りかけなので、URL で名指した時だけ使う。
// 段と shader の食い違いは native の試験（crates/app/src/light.rs）が見る。ここでは、ブラウザで本当に描けるかを見る。
import { expect, test } from '@playwright/test';
import { SAMPLE, SPACE_BG, body, collectProblems, colorGap, openReady, probeColor } from './helpers';

for (const [name, shape] of [
  ['玉', ''],
  ['形', '&shape=outputTokens'],
]) {
  test(`#draw=lite で開くと、${name}の点を新しい描き方で描く（console の誤りと CSP の違反は 0）`, async ({ page }) => {
    const problems = collectProblems(page);
    await openReady(page, `/#view=space&draw=lite${shape}`);
    await expect(body(page)).toHaveAttribute('data-renderer', 'gpu');
    await expect(body(page)).toHaveAttribute('data-draw', 'lite');
    await expect(body(page)).toHaveAttribute('data-drawn', String(SAMPLE.month.points));
    // 点の中心の画素は、地の色でない（段のどれかが描けなければ、地の色のまま）。
    await expect.poll(async () => colorGap(await probeColor(page), SPACE_BG), { message: '点の画素と、地の色の差' }).toBeGreaterThan(40);
    expect(problems).toEqual([]);
  });
}

test('小数の絵に描けない WebGL2 では、空間は描けない旨だけを出し、散布図は使える', async ({ page }) => {
  const problems = collectProblems(page);
  // 描く環境の代わり: 小数の絵に描く拡張を持たない WebGL2（WebGPU も無い）。
  await page.addInitScript(() => {
    const missing = (name: string) => /color_buffer_(half_)?float/i.test(name);
    const { getExtension, getSupportedExtensions } = WebGL2RenderingContext.prototype;
    WebGL2RenderingContext.prototype.getExtension = function (this: WebGL2RenderingContext, name: string) {
      return missing(name) ? null : getExtension.call(this, name);
    } as typeof getExtension;
    WebGL2RenderingContext.prototype.getSupportedExtensions = function () {
      return getSupportedExtensions.call(this)?.filter((name) => !missing(name)) ?? null;
    };
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
  });
  await openReady(page, '/#view=space&draw=lite');
  await expect(body(page)).toHaveAttribute('data-draw', 'none');
  await expect(body(page)).toHaveAttribute('data-drawn', '0');
  await expect(body(page)).toHaveAttribute('data-probe', '');

  const other = await page.context().newPage();
  const others = collectProblems(other);
  await openReady(other, '/#draw=lite');
  await expect(body(other)).toHaveAttribute('data-view', 'scatter');
  await expect(body(other)).toHaveAttribute('data-points', String(SAMPLE.month.points));
  await other.close();
  expect([...problems, ...others]).toEqual([]);
});
