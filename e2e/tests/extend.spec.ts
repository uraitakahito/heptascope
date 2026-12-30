// 読み足し（docs/src/ui.md の「期間と読み直し」）。データソースが手がかり appendOnly を書いた表は、自動の読み直しで期間の全部でなく、
// 持っている答えの終わりから 3 時間遡った時刻から今までを読み、持っている行と継ぐ。見本の records は appendOnly を書かないので、
// 画面へ渡る /api/frame の答えに足す。時は page.clock.setFixedTime で進める（ほかの時計は止めない）。
import { SAMPLE, body, collectProblems, expectCounts, openReady, test, expect } from './helpers';

const HOUR = 60 * 60 * 1000;
const MINUTE = 60 * 1000;

test('足すだけの表は、10 分の後に直近 3 時間だけを読み足し、行の数は替わらず、全部を読み始めた時刻も替わらない', async ({ page }) => {
  const problems = collectProblems(page);
  const asked: URL[] = [];
  await page.route('**/api/frame*', async (route) => {
    asked.push(new URL(route.request().url()));
    const response = await route.fetch();
    const frame = await response.json();
    frame.hints = { ...frame.hints, appendOnly: true };
    await route.fulfill({ response, json: frame });
  });
  await openReady(page);
  await expect(body(page)).toHaveAttribute('data-read', 'full');
  await expectCounts(page, SAMPLE.month);
  const first = asked.at(-1)!;
  const to = Date.parse(first.searchParams.get('to')!);
  // 10 分たつと、自分で読み足す（窓の初めは、持っている答えの終わりから 3 時間前）。10 分は初めの読みから数える（to は、初めに
  // 読んだ時のブラウザの今を秒に切り捨てた物）。ブラウザの時計は NOW から流れているので、NOW から数えると、開くのに掛かった分だけ
  // 足りなくなりうる。
  await page.clock.setFixedTime(to + 10 * MINUTE + 5000);
  await expect(body(page)).toHaveAttribute('data-read', 'extend');
  const extend = asked.at(-1)!;
  expect(Date.parse(extend.searchParams.get('from')!)).toBe(to - 3 * HOUR);
  // 見本の行は 3 時間の内に無いか、同じ行を返すので、継いだ答えの数は全部を読んだ時と同じ。
  await expectCounts(page, SAMPLE.month);
  // 全部を読み始めた時刻は、初めの読みの問いの to（秒まで）のまま。
  await expect(body(page)).toHaveAttribute('data-full-at', first.searchParams.get('to')!);
  expect(problems).toEqual([]);
});
