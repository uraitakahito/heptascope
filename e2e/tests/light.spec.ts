// 空間の点の、光を計算する描き方（docs/src/ui.md の URL の引数 `draw`）。作りかけなので、URL で名指した時だけ使う。
// 段と shader の食い違いは native の試験（crates/app/src/light.rs）が見る。ここでは、ブラウザで本当に描けるかを見る。
import { expect, test } from '@playwright/test';
import { SAMPLE, SPACE_BG, body, collectProblems, colorGap, openReady, probeColor, probeColors, probeLegend } from './helpers';

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

for (const [draw, name, shape] of [
  ['lite', '玉', ''],
  ['lite', '形', '&shape=outputTokens'],
  ['full', '玉', ''],
  ['full', '形', '&shape=outputTokens'],
]) {
  test(`#draw=${draw} で開くと、${name}の点を新しい描き方で描き、点の中心は凡例の色に近い（console の誤りと CSP の違反は 0）`, async ({ page }) => {
    const problems = collectProblems(page);
    await openReady(page, `/#view=space&draw=${draw}${shape}`);
    await expect(body(page)).toHaveAttribute('data-renderer', 'gpu');
    await expect(body(page)).toHaveAttribute('data-draw', draw);
    await expect(body(page)).toHaveAttribute('data-drawn', String(SAMPLE.month.points));
    // 段のどれかが描けなければ地の色のまま、光が 1 を越えれば白、影や陰が掛かりすぎれば黒に寄る。立体は、中心に見える面が
    // 目に向いていないので、玉より少し離れてよい。
    const legend = await probeLegend(page);
    await expect
      .poll(async () => colorGap(await probeColor(page), legend), { message: `点の中心の画素と、凡例の色 ${legend} の差` })
      .toBeLessThan(shape ? 60 : 30);
    expect(problems).toEqual([]);
  });
}

for (const draw of ['lite', 'full']) {
  test(`#draw=${draw} では、表示する期間の外の点を、色の無い透けた物で描く`, async ({ page }) => {
    const problems = collectProblems(page);
    // 直近 3 日の窓: 見本の直近の 5 点は内、10 日前の 1 点は外（window.spec.ts と同じ）。
    const now = Date.now();
    const window = `${new Date(now - 3 * DAY).toISOString()}/${new Date(now + HOUR).toISOString()}`;
    await openReady(page, `/#view=space&draw=${draw}&window=${window}`);
    await expect(body(page)).toHaveAttribute('data-inside', String(SAMPLE.month.points - 1));
    await expect(body(page)).toHaveAttribute('data-drawn', String(SAMPLE.month.points));
    // 点の周り（17×17 の画素）に、玉の縁か映る灯りの、地より明るい画素が在り、いちばん明るい所にも色みが無い。
    const around = await probeColors(page, 'data-probe-outside', 8);
    const bright = around.reduce((a, b) => (colorGap(b, SPACE_BG) > colorGap(a, SPACE_BG) ? b : a));
    expect(colorGap(bright, SPACE_BG), `いちばん明るい画素 ${bright} と、地の色の差`).toBeGreaterThan(30);
    expect(Math.max(...bright) - Math.min(...bright), `いちばん明るい画素 ${bright} の色み`).toBeLessThan(60);
    // 窓の内の点は、色のまま。
    expect(colorGap(await probeColor(page), await probeLegend(page)), '窓の内の点の中心と、凡例の色の差').toBeLessThan(30);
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
