// タイムライン（docs/src/ui.md の「タイムライン」）。canvas の中の帯は DOM から引けないので、入口の URL の `#window`・`#play` で開き、
// 再生を止めるのは Space の鍵で見る。
import { expect, test, type Page } from '@playwright/test';
import { SAMPLE, body, collectProblems, openReady, probeColor, probeLegend, settled } from './helpers';

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

const windowOf = (page: Page) => body(page).getAttribute('data-window');

test('#play=1 で開くと再生し、窓が進む。Space で止めると、窓は止まる', async ({ page }) => {
  const problems = collectProblems(page);
  await openReady(page, '/#view=space&play=1');
  await expect(body(page)).toHaveAttribute('data-playing', 'true');
  // 窓は、期間の初めから 1 日の幅で始まり、時刻（poll に渡す今の時刻）の差で進む。
  const first = await windowOf(page);
  expect(first, 'data-window が在る').toMatch(/^\S+\/\S+$/);
  await expect.poll(() => windowOf(page), { message: '再生している間、data-window が替わる' }).not.toBe(first);

  // 鍵は、canvas に focus が在る時だけ画面に届く。
  await page.locator('#screen').focus();
  await page.keyboard.press('Space');
  await expect(body(page)).toHaveAttribute('data-playing', 'false');
  const stopped = await windowOf(page);
  // 止めた後は、時がたっても窓は動かない（20 秒で期間を渡る速さなら、1 秒で期間の 20 分の 1 進むはず）。
  await page.waitForTimeout(1_000);
  expect(await windowOf(page)).toBe(stopped);
  expect(problems).toEqual([]);
});

test('#window で開くと、窓の内の点と外の点を数え分け、どちらも描く（GPU）', async ({ page }) => {
  const problems = collectProblems(page);
  // 直近 3 日の窓: 見本の直近の 5 点は内、10 日前の 1 点（u-tpm-old）は外。終わりは期間の終わりに縮める。
  const now = Date.now();
  const window = `${new Date(now - 3 * DAY).toISOString()}/${new Date(now + HOUR).toISOString()}`;
  await openReady(page, `/#view=space&window=${window}`);
  await expect(body(page)).toHaveAttribute('data-renderer', 'gpu');
  await expect(body(page)).toHaveAttribute('data-window', /^\S+\/\S+$/);
  await expect(body(page)).toHaveAttribute('data-playing', 'false');
  await expect(body(page)).toHaveAttribute('data-inside', String(SAMPLE.month.points - 1));
  // 窓の外の点も描く（数える）。その絵は light.spec.ts が見る。
  await expect(body(page)).toHaveAttribute('data-drawn', String(SAMPLE.month.points));
  await expect(body(page)).toHaveAttribute('data-probe-outside', /^\S+,\S+$/);
  expect(problems).toEqual([]);
});

test('窓の外のガラスの点は、重なった窓の内の点を消さない（GPU の深さ）', async ({ page }) => {
  const problems = collectProblems(page);
  // X・Y は、見本のどの点でも値の同じ列（どの点も、箱の真ん中の縦の線に並ぶ）、Z は出力トークン、大きさは agent type（Explore が
  // 大きい）。10 日前の 1 点（u-tpm-old。出力 400）だけが窓の内。上から見下ろすと、窓の外の大きな点（u-se-explore。出力 500）と、
  // 出力 400 の点（u-tpm-1・u-other-1。同じ所）が、窓の内の点に重なる。
  const now = Date.now();
  const window = `${new Date(now - 12 * DAY).toISOString()}/${new Date(now - 5 * DAY).toISOString()}`;
  await openReady(page, `/#view=space&draw=lite&x=peakTotalInputTokens&y=totalInputTokensPerRequest&z=outputTokens&zscale=linear&size=agent&window=${window}`);
  await expect(body(page)).toHaveAttribute('data-inside', '1');
  // 下へ引いて、いちばん上から見下ろす向きにする（高さの角は上限で止まる）。
  const box = (await page.locator('#screen').boundingBox())!;
  const [cx, cy] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(cx, cy - 200);
  await page.mouse.down();
  for (let k = 1; k <= 20; k++) await page.mouse.move(cx, cy - 200 + k * 20);
  await page.mouse.up();
  // 窓の内の点の中心は、手前のガラスを透けて、凡例の色みが見える（ガラスに映る灯りの分は白へ寄る。ガラスが点を消せば、床の
  // 灰になる）。
  await settled(page);
  const tint = (color: [number, number, number]) => Math.max(...color) - Math.min(...color);
  const legend = await probeLegend(page);
  const seen = await probeColor(page);
  expect(tint(seen), `窓の内の点の画素 ${seen} の色み（凡例の色は ${legend}）`).toBeGreaterThan(tint(legend) / 2);
  expect(problems).toEqual([]);
});
