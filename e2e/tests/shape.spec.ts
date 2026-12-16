// 点の形（docs/src/ui.md の「点の形」）。形は GPU の別の描き方（自前の絵に描いて重ねる）なので、ブラウザで本当に描かれるかを見る。
// 左の盤の選びは canvas の中で DOM から押せないので、入口の URL の `#shape` で開く。
import { expect, test } from '@playwright/test';
import { OUTSIDE_SEEN, SAMPLE, SPACE_BG, body, collectProblems, colorGap, openReady, probeColor, probeColors } from './helpers';

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

test('#shape で開くと、点を段の形で GPU が描き、窓の外の点は灰の形になる（console の誤りと CSP の違反は 0）', async ({ page }) => {
  const problems = collectProblems(page);
  // 直近 3 日の窓: 見本の直近の 5 点は内、10 日前の 1 点は外（window.spec.ts と同じ）。
  const now = Date.now();
  const window = `${new Date(now - 3 * DAY).toISOString()}/${new Date(now + HOUR).toISOString()}`;
  await openReady(page, `/#view=space&shape=outputTokens&window=${window}`);
  await expect(body(page)).toHaveAttribute('data-renderer', 'gpu');
  await expect(body(page)).toHaveAttribute('data-shape', 'outputTokens');
  // 段ごとの点の数。時の窓では分け直さないので、窓の外の点も入れた、期間の点の数になる。
  const steps = (await body(page).getAttribute('data-shape-steps'))!;
  expect(steps).toMatch(/^\d+(,\d+){3}$/);
  expect(steps.split(',').reduce((sum, n) => sum + Number(n), 0)).toBe(SAMPLE.month.points);
  await expect(body(page)).toHaveAttribute('data-inside', String(SAMPLE.month.points - 1));
  await expect(body(page)).toHaveAttribute('data-drawn', String(SAMPLE.month.points));

  // 窓の外の点の中心の周りに、灰の画素が在る（格子の線が透けうるので、3×3 の内でいちばん灰に近い物を見る）。
  let outside: [number, number, number] = [0, 0, 0];
  await expect
    .poll(
      async () => {
        const colors = await probeColors(page, 'data-probe-outside', 1);
        outside = colors.reduce((a, b) => (colorGap(b, OUTSIDE_SEEN) < colorGap(a, OUTSIDE_SEEN) ? b : a));
        return colorGap(outside, SPACE_BG);
      },
      { message: '窓の外の点の画素と、地の色の差' },
    )
    .toBeGreaterThan(15);
  expect(Math.max(...outside) - Math.min(...outside), '窓の外の点の画素は、色みの無い灰').toBeLessThan(25);
  // 窓の内の点の中心の画素は、灰でも地の色でもない（何も描かれなければ、地の色のまま）。
  const inside = await probeColor(page);
  expect(colorGap(inside, SPACE_BG), '窓の内の点の画素と、地の色の差').toBeGreaterThan(40);
  expect(colorGap(inside, OUTSIDE_SEEN), '窓の内の点の画素と、灰の差').toBeGreaterThan(40);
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
