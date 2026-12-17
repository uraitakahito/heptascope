// 列の用語の項（term）。項の URL は、データソースの frame が列に書く（heptascope の設定ではない）。
// 相手は、term を持つ見本（e2e/frame-stub.mjs のパス /records-configured）を読む heptascope（playwright.config.ts の 3 つ目の heptascope）と、
// term の無い見本（パス /records）を読む heptascope（baseURL）。
// 用語集の道具は起こさない（画面は link を開くだけで、先を読まない）。
import { expect, test } from '@playwright/test';
import { CONFIGURED, HEPTASCOPE, body, collectProblems, openReady } from './helpers';

test('frame の列が term を持てば、割り当ての欄の用語の項を data-terms に書く（散布図の既定の大きさは出力トークン）', async ({ page }) => {
  const problems = collectProblems(page);
  await openReady(page, `${CONFIGURED}/`);
  await expect(body(page)).toHaveAttribute(
    'data-terms',
    'size=http://127.0.0.1:8808/glossary/records.output-tokens',
  );
  expect(problems).toEqual([]);
});

test('frame の列に term が無ければ、どの欄にも用語の項は無い（data-terms が空）', async ({ page }) => {
  const problems = collectProblems(page);
  await openReady(page, `${HEPTASCOPE}/`);
  await expect(body(page)).toHaveAttribute('data-terms', '');
  expect(problems).toEqual([]);
});
