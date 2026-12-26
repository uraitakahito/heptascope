// 点の形（docs/src/ui.md の「点の形」）。ブラウザで本当に描かれるかを見る。
// 左の盤の選びは canvas の中で DOM から押せないので、入口の URL の `#shape` で開く。
import { expect, test } from '@playwright/test';
import { SAMPLE, SPACE_BG, body, collectProblems, colorGap, openReady, probeColors, probeNearLegend, settled } from './helpers';

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

test('#shape で開くと、点を段の形で GPU が描き、窓の外の点は色の無い形になる（console の誤りと CSP の違反は 0）', async ({ page }) => {
  const problems = collectProblems(page);
  // 直近 3 日の窓: 見本の直近の 5 点は内、10 日前の 1 点は外（window.spec.ts と同じ）。
  const now = Date.now();
  const window = `${new Date(now - 3 * DAY).toISOString()}/${new Date(now + HOUR).toISOString()}`;
  await openReady(page, `/#view=space&draw=lite&shape=outputTokens&window=${window}`);
  await expect(body(page)).toHaveAttribute('data-renderer', 'gpu');
  await expect(body(page)).toHaveAttribute('data-shape', 'outputTokens');
  // 段ごとの点の数。時の窓では分け直さないので、窓の外の点も入れた、期間の点の数になる。
  const steps = (await body(page).getAttribute('data-shape-steps'))!;
  expect(steps).toMatch(/^\d+(,\d+){3}$/);
  expect(steps.split(',').reduce((sum, n) => sum + Number(n), 0)).toBe(SAMPLE.month.points);
  await expect(body(page)).toHaveAttribute('data-inside', String(SAMPLE.month.points - 1));
  await expect(body(page)).toHaveAttribute('data-drawn', String(SAMPLE.month.points));

  await settled(page);
  // 窓の外の点の周り（17×17 の画素）に、地より明るく、色みの無い画素が在る。
  const around = await probeColors(page, 'data-probe-outside', 8);
  const bright = around.reduce((a, b) => (colorGap(b, SPACE_BG) > colorGap(a, SPACE_BG) ? b : a));
  expect(colorGap(bright, SPACE_BG), '窓の外の点のいちばん明るい画素と、地の色の差').toBeGreaterThan(30);
  expect(Math.max(...bright) - Math.min(...bright), '窓の外の点のいちばん明るい画素の色み').toBeLessThan(60);
  // 窓の内の点の中心の画素は地の色でなく、中心の周り（17×17 の画素）に、凡例の色に近い画素が在る（灯りを映す面は白へ寄るので、
  // 色は中心の 1 画素では見ない）。
  const { seen, legend, at } = await probeNearLegend(page, 8);
  expect(colorGap(seen, legend), `窓の内の点の、凡例の色 ${legend} にいちばん近い画素 ${seen}（中心から ${at}）との差`).toBeLessThan(60);
  expect(problems).toEqual([]);
});

test('形は空間だけ: 散布図では形の印が空で、形に選べない項目は読み飛ばす（丸のまま）', async ({ page }) => {
  const problems = collectProblems(page);
  await openReady(page, '/#shape=outputTokens');
  await expect(body(page)).toHaveAttribute('data-view', 'scatter');
  await expect(body(page)).toHaveAttribute('data-shape', '');
  await expect(body(page)).toHaveAttribute('data-shape-steps', '');

  // 入口の URL を読むのは開いた時だけなので、別の page で開く。
  const other = await page.context().newPage();
  const others = collectProblems(other);
  await openReady(other, '/#view=space&shape=model');
  await expect(body(other)).toHaveAttribute('data-renderer', 'gpu');
  await expect(body(other)).toHaveAttribute('data-shape', '');
  await expect(body(other)).toHaveAttribute('data-shape-steps', '');
  await other.close();
  expect([...problems, ...others]).toEqual([]);
});
