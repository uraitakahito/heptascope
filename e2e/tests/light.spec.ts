// 空間の点の、光を計算する描き方（docs/src/ui.md の「点の描き方」）。段と shader の食い違いは native の試験（crates/app/src/light.rs）が、
// 遅い時の切り替えの決めは crates/app/src/pace.rs の試験が見る。ここでは、ブラウザで本当に描けるかを見る。
// 描き方は URL の `draw` で決め打ちにし（自動に任せると、流す環境の速さで絵が替わる）、絵が替わらなくなってから画素を読む。
// 描く環境で絵は少しずつ違うので、画素ごとの版の比べはしない。
import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import {
  SAMPLE, SPACE_BG, body, collectProblems, colorGap, colorsAt, openReady, probeAt, probeColor, probeColors, probeLegend, probeNearLegend, settled,
} from './helpers';

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

// GPU の無い環境（CI）では、きれいな描き方が止まるまでに 1 枚の画面で 15〜20 秒かかる。`settled` の 60 秒を、2 枚の画面で待てる長さにする。
test.describe.configure({ timeout: 150_000 });

for (const [draw, name, shape] of [
  ['lite', '玉', ''],
  ['lite', '形', '&shape=outputTokens'],
  ['full', '玉', ''],
  ['full', '形', '&shape=outputTokens'],
]) {
  test(`#draw=${draw} で開くと、${name}の点を描き、点は凡例の色に近い（玉は中心・形は中心の周りの画素。console の誤りと CSP の違反は 0）`, async ({ page }) => {
    const problems = collectProblems(page);
    await openReady(page, `/#view=space&draw=${draw}${shape}`);
    await expect(body(page)).toHaveAttribute('data-renderer', 'gpu');
    await expect(body(page)).toHaveAttribute('data-draw', draw);
    await expect(body(page)).toHaveAttribute('data-drawn', String(SAMPLE.month.points));
    // 段のどれかが描けなければ地の色のまま、光が 1 を越えれば白、影や陰が掛かりすぎれば黒に寄る。玉は中心の画素で見る。
    // 立体は、中心の 1 画素に灯りを映す面（白へ寄る）が掛かりうるので、中心の画素が地の色でないことを見た上で、中心の周り
    // （17×17 の画素）でいちばん近い画素で見て、目に向いていない面の分だけ、玉より少し離れてよい。
    await settled(page);
    const { seen, legend, at } = shape
      ? await probeNearLegend(page, 8)
      : { seen: await probeColor(page), legend: await probeLegend(page), at: '0,0' };
    expect(colorGap(seen, legend), `点の画素 ${seen}（中心から ${at}）と、凡例の色 ${legend} の差`).toBeLessThan(shape ? 60 : 30);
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
    await settled(page);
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

for (const draw of ['lite', 'full']) {
  test(`#draw=${draw} では、表示する期間の外の点がいくつ重なっても、白く飛ばない`, async ({ page }) => {
    const problems = collectProblems(page);
    // 見本の行を、セッションだけ変えて 300 倍にする（別の点になる）。軸はどれも、見本のどの点でも値の同じ列なので、みな 1 か所に重なる。
    await page.route('**/api/frame*', async (route) => {
      const response = await route.fetch();
      const frame = await response.json();
      const session = frame.fields.findIndex((field: { name: string }) => field.name === 'sessionId');
      frame.values = frame.values.map((column: unknown[], k: number) =>
        Array.from({ length: 300 }, (_, copy) => column.map((value) => (k === session ? `${value}-${copy}` : value))).flat());
      await route.fulfill({ response, json: frame });
    });
    // どの点も入らない窓。
    const now = Date.now();
    const window = `${new Date(now - 25 * DAY).toISOString()}/${new Date(now - 24 * DAY).toISOString()}`;
    await openReady(page, `/#view=space&draw=${draw}&x=totalInputTokensPerRequest&y=totalInputTokensPerRequest&z=peakTotalInputTokens&window=${window}`);
    await expect(body(page)).toHaveAttribute('data-drawn', String(SAMPLE.month.points * 300));
    await expect(body(page)).toHaveAttribute('data-inside', '0');
    await settled(page);
    // 玉の真ん中は、灯りがほとんど映らない所。1 つ分の光なら暗く、足し合わせると白くなる。
    const middle = brightness(await probeColors(page, 'data-probe-outside', 2));
    expect(middle, '重なったガラスの真ん中の明るさ').toBeLessThan(128);
    expect(problems).toEqual([]);
  });
}

/** 明るさ（0〜255）の、並びの真ん中（細い線の画素に左右されない）。 */
function brightness(colors: [number, number, number][]): number {
  const sorted = colors.map(([r, g, b]) => 0.2126 * r + 0.7152 * g + 0.0722 * b).sort((a, b) => a - b);
  return sorted[sorted.length >> 1];
}

for (const draw of ['lite', 'full']) {
  test(`#draw=${draw} では、点の真下の床に影が落ちる`, async ({ page }) => {
    const problems = collectProblems(page);
    // 軸はどれも数の列にする（カテゴリの軸の散らしは、点の時刻で替わる）。Y・Z は、見本のどの点でも値の同じ列なので、点は箱の
    // 真ん中の高さで X に並び、いちばん大きい点（リクエスト数 2・出力 1,300）の隣は、離れている（出力 500 と 2,700）。
    const slots = 'x=outputTokens&y=totalInputTokensPerRequest&z=peakTotalInputTokens&size=apiRequestCount';
    await openReady(page, `/#view=space&draw=${draw}&${slots}`);
    await settled(page);
    const floor = await probeAt(page, 'data-probe-floor');
    const shadowed = brightness(await colorsAt(page, floor, 2));

    // 影を消した絵: どの点も入らない窓で開く（目も箱も同じ。期間の外の点は影を落とさない）。
    const now = Date.now();
    const window = `${new Date(now - 25 * DAY).toISOString()}/${new Date(now - 24 * DAY).toISOString()}`;
    const other = await page.context().newPage();
    await openReady(other, `/#view=space&draw=${draw}&${slots}&window=${window}`);
    await expect(body(other)).toHaveAttribute('data-inside', '0');
    await settled(other);
    const lit = brightness(await colorsAt(other, floor, 2));
    await other.close();
    expect(shadowed, `床の明るさ（影が無ければ ${lit}）`).toBeLessThan(lit * 0.8);
    expect(problems).toEqual([]);
  });
}

/** WebGPU を持たず、WebGL2 の描く環境の名が `renderer` のブラウザにする。 */
async function onWebGl2(page: Page, renderer: string): Promise<void> {
  await page.addInitScript((name) => {
    Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
    const { getParameter } = WebGL2RenderingContext.prototype;
    const UNMASKED_RENDERER = 0x9246;
    WebGL2RenderingContext.prototype.getParameter = function (this: WebGL2RenderingContext, key: number) {
      return key === UNMASKED_RENDERER ? name : getParameter.call(this, key);
    };
  }, renderer);
}

for (const [renderer, draw] of [
  ['ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (Subzero) (0x0000C0DE)), SwiftShader driver)', 'lite'],
  ['ANGLE (Apple, ANGLE Metal Renderer: Apple M4, Unspecified Version)', 'full'],
]) {
  test(`描き方を名指さなければ、描く環境が ${renderer.slice(0, 13)}… なら ${draw} で描き始める`, async ({ page }) => {
    const problems = collectProblems(page);
    await onWebGl2(page, renderer);
    await openReady(page, '/#view=space');
    await expect(body(page)).toHaveAttribute('data-draw', draw);
    expect(problems).toEqual([]);
  });
}

test('GPU が落ちると、画面をしまい、読み込み直すように頼む字を出す', async ({ page }) => {
  await onWebGl2(page, 'ANGLE');
  await openReady(page, '/#view=space&draw=lite');
  await expect(page.locator('#message')).toBeHidden();
  await page.evaluate(() => {
    const context = (document.getElementById('screen') as HTMLCanvasElement).getContext('webgl2');
    context!.getExtension('WEBGL_lose_context')!.loseContext();
  });
  await expect(page.locator('#message')).toHaveText(/^GPU が止まったので/);
  await expect(page.locator('#screen')).toBeHidden();
});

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
  await openReady(page, '/#view=space');
  await expect(body(page)).toHaveAttribute('data-draw', 'none');
  await expect(body(page)).toHaveAttribute('data-drawn', '0');
  await expect(body(page)).toHaveAttribute('data-probe', '');

  const other = await page.context().newPage();
  const others = collectProblems(other);
  await openReady(other, '/');
  await expect(body(other)).toHaveAttribute('data-view', 'scatter');
  await expect(body(other)).toHaveAttribute('data-points', String(SAMPLE.month.points));
  await other.close();
  expect([...problems, ...others]).toEqual([]);
});
