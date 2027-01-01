// 試験の道具。
import { test as base, expect, type Page } from '@playwright/test';
import { request as httpRequest, type IncomingHttpHeaders } from 'node:http';
import { inflateSync } from 'node:zlib';

/**
 * 試験の「今」（UNIX の時刻のミリ秒。playwright.config.ts の NOW）。データソースの代わり（frame-stub.mjs）は、この時刻から見本の行を
 * 置き、どの試験のブラウザの時計も、この時刻から流れる（下の `test`）。試験の側で窓や問いの時刻を作る時も、本当の今でなく、これを使う。
 */
export const NOW = Date.parse(process.env.HEPTASCOPE_E2E_NOW ?? '');

/**
 * 試験（`@playwright/test` の `test` の代わりに使う）。どの context も、ブラウザの時計を `NOW` にしてから使う（`setSystemTime`:
 * Date だけを替え、時は流れたまま。timer は止めない）。画面は点のまとめの鍵の時刻から点のずらしを決めるので、本当の今で開くと、
 * UTC の時ごとに点の置き場が替わり、写しの画素を見る試験が時によって落ちる。
 */
export const test = base.extend({
  context: async ({ context }, use) => {
    await context.clock.setSystemTime(NOW);
    await use(context);
  },
});
export { expect };

/** どの heptascope でも HEPTASCOPE_SOURCES の初めに書くデータソースの名（既定のデータソースは書かない）。使用量の見本（e2e/frame-stub.mjs のパス /records）。 */
export const RECORDS = 'records';

/** 見本の行を読める heptascope（baseURL と同じ。データソースは records の 1 つ）。 */
export const HEPTASCOPE = `http://127.0.0.1:${process.env.HEPTASCOPE_E2E_PORT}`;

/** データソースに届かない heptascope（だれも待ち受けていない port に向けて起こした物）。 */
export const DOWN = `http://127.0.0.1:${process.env.HEPTASCOPE_E2E_DOWN_PORT}`;

/**
 * 列の用語の項・値からの link・値の解説を frame が持つ見本（frame-stub.mjs のパス /records-configured。行は上と同じ）を読む
 * heptascope（playwright.config.ts の 3 つ目の heptascope）。
 */
export const CONFIGURED = `http://127.0.0.1:${process.env.HEPTASCOPE_E2E_CONFIGURED_PORT}`;

/** データソースを 2 つ（records と、frame-stub.mjs の e2e）設定した heptascope（playwright.config.ts の 4 つ目の heptascope）。 */
export const WITH_SOURCES = `http://127.0.0.1:${process.env.HEPTASCOPE_E2E_SOURCES_PORT}`;

/** データソースの代わり（e2e/frame-stub.mjs）。 */
export const FRAME_STUB = `http://127.0.0.1:${process.env.HEPTASCOPE_E2E_FRAME_STUB_PORT}`;

/** データソースを 3 つ（records と、frame-stub.mjs の e2e と tracker）設定した heptascope（playwright.config.ts の 5 つ目の heptascope）。 */
export const WITH_JOINS = `http://127.0.0.1:${process.env.HEPTASCOPE_E2E_JOINS_PORT}`;

/**
 * ページで返すデータソースを 3 つ（frame-stub.mjs の pages・pages-slow・source-cut）、records に続けて設定した heptascope
 * （playwright.config.ts の 6 つ目の heptascope）。
 */
export const WITH_PAGES = `http://127.0.0.1:${process.env.HEPTASCOPE_E2E_PAGES_PORT}`;

/**
 * ページで返すデータソース（frame-stub.mjs）の名と、画面が数える数。heptascope は 1 つの問いで 64 ページ（server の上限
 * SOURCE_MAX_PAGES）まで辿り、そこで止めて、最後に読めたページの next を付けて返す。
 */
export const PAGED = {
  /** 150 ページ・1 ページ 2 行（300 行）。 */
  pages: {
    name: 'pages',
    /** みな読んだ行の数。 */
    rows: 300,
    /** heptascope が 1 つの問いで読む行の数（64 ページ × 2 行）。 */
    cut: 128,
    /** 画面が続きを聞く問いの next（URL の符号を解いた字）。3 つ目の問いの 44 行で終わる。 */
    nexts: ['ページ 64+&#', 'ページ 128+&#'],
  },
  /** 1000 ページ（2000 行）。next の在るページは 25 ms 待って返す。 */
  slow: { name: 'pages-slow', rows: 2000 },
  /**
   * /pages と同じ形で、ページ 100 を 502 で返す。heptascope の 1 つ目の問いは 128 行で、2 つ目の問い（続き）は 502 になる。
   */
  broken: { name: 'pages-broken', cut: 128 },
  /** データソースが自分で切った答え（truncatedBy: size・next 在り）の 1 ページ・2 行。 */
  cut: { name: 'source-cut', rows: 2 },
};

/**
 * frame-stub.mjs の tracker の表が述べる結び（tracker の課題の見積もりの表と、e2e の usage の表を、課題で結ぶ。課題の表の
 * 課題をみな残す）を、画面が結んだ時の数。
 */
export const JOINED = {
  id: 'issue-cost',
  /** データソースのまま（tracker の既定の表）: 4 行・4 点（課題 A-1・A-2・A-3 と、課題の無い行）。 */
  source: { rows: 4, points: 4 },
  /** 結んだ点: 素の行は 4 + 5 行・点は課題の表の課題ごとに 3 つ。 */
  counts: { rows: 9, points: 3 },
  /** 結んだ点の欄（画面の一般の決め方で埋める。散布図）。 */
  slots: { x: '0.time', y: '0.points', color: 'issue', size: '1.cost' },
  /**
   * 結べなかった物（表ごとに <鍵の無い行>/<相手の無い鍵>。主の量の和）: 課題の表は課題の無い行の見積もり 1、使用量の表は
   * 課題の無い行の額 0.25 と、課題の表に無い B-9 の額 4。
   */
  unmatched: '1/0,0.25/4',
};

/** 使用量でない形のデータソース（frame-stub.mjs の e2e）の frame を、画面が数えた時の数と、手がかりの初めの割り当て（散布図）。 */
export const STUB = {
  name: 'e2e',
  /** 5 行・4 点（同じ 1 時間の枠・同じ repo の初めの 2 行が、1 点にまとまる）。 */
  counts: { rows: 5, points: 4 },
  slots: { x: 'time', y: 'minutes', color: 'repo', size: 'runs' },
};

/**
 * 見本の行（frame-stub.mjs の records の使用量の表。stub が、試験の「今」（NOW）から作る）を、画面が数えた時の数。
 * 在るのは 8 行: 直近の 6 行（うち 2 行は、同じセッション・同じ 10 分の枠・同じモデル・同じ agent type で、1 点にまとまる）と、
 * 10 日前の 1 行と、40 日前の 1 行。
 */
export const SAMPLE = {
  /** 直近 7 日: 6 行・5 点。 */
  week: { rows: 6, points: 5 },
  /** 直近 31 日（初めの期間）: 7 行・6 点。 */
  month: { rows: 7, points: 6 },
  /** 直近 90 日: 8 行・7 点。 */
  quarter: { rows: 8, points: 7 },
};

/** console の誤り・script の例外・CSP の違反を集める。警告（egui の `Canvas2D … willReadFrequently` など）は数えない。 */
export function collectProblems(page: Page): string[] {
  const problems: string[] = [];
  page.on('console', (message) => {
    if (message.type() === 'error') problems.push(`console: ${message.text()}`);
  });
  page.on('pageerror', (error) => problems.push(`pageerror: ${error.message}`));
  void page.addInitScript(() => {
    document.addEventListener('securitypolicyviolation', (e) => console.error(`csp: ${e.violatedDirective} ${e.blockedURI}`));
  });
  return problems;
}

/** `document.body` の `data-` の欄（画面が書く今の状態。docs/src/ui.md の「`data-` の欄」）。 */
export const body = (page: Page) => page.locator('body');

/** 入口（`url`）を開き、画面が行を出す（`data-state` が `ready`）まで待つ。 */
export async function openReady(page: Page, url = '/'): Promise<void> {
  await page.goto(url);
  await expect(body(page)).toHaveAttribute('data-state', 'ready');
}

/** 欄の割り当て（`data-x`・`data-y`・`data-color`・`data-size`）。 */
export async function expectSlots(page: Page, x: string, y: string, color: string, size: string): Promise<void> {
  await expect(body(page)).toHaveAttribute('data-x', x);
  await expect(body(page)).toHaveAttribute('data-y', y);
  await expect(body(page)).toHaveAttribute('data-color', color);
  await expect(body(page)).toHaveAttribute('data-size', size);
}

/** 行の数と点の数（`data-rows`・`data-points`）。 */
export async function expectCounts(page: Page, counts: { rows: number; points: number }): Promise<void> {
  await expect(body(page)).toHaveAttribute('data-rows', String(counts.rows));
  await expect(body(page)).toHaveAttribute('data-points', String(counts.points));
}

export type Raw = { status: number; headers: IncomingHttpHeaders; body: Buffer };

/** HTTP の答えを、そのまま取る（縮めた本文を開かない。Playwright の `request` は、gzip の本文を自分で開く）。 */
export function raw(url: string, headers: Record<string, string> = {}): Promise<Raw> {
  return new Promise((resolve, reject) => {
    httpRequest(url, { headers }, (response) => {
      const chunks: Buffer[] = [];
      response.on('data', (chunk: Buffer) => chunks.push(chunk));
      response.on('end', () => resolve({ status: response.statusCode ?? 0, headers: response.headers, body: Buffer.concat(chunks) }));
      response.on('error', reject);
    })
      .on('error', reject)
      .end();
  });
}

/**
 * PNG（Playwright の写し。8 bit の RGB か RGBA・interlace なし）の大きさと、色の数を数える。
 * 絵の比べはしない: 「1 色で塗りつぶした絵ではない」ことを見るためだけに使う。
 */
export function pngColors(png: Buffer): { width: number; height: number; colors: number } {
  const { width, height, pixels } = pngPixels(png);
  const colors = new Set(pixels.map(([r, g, b]) => (r << 16) | (g << 8) | b));
  return { width, height, colors: colors.size };
}

/** PNG（Playwright の写し。8 bit の RGB か RGBA・interlace なし）の大きさと、画素の色（RGB。左上から行ごと）。 */
function pngPixels(png: Buffer): { width: number; height: number; pixels: [number, number, number][] } {
  expect(png.subarray(1, 4).toString('latin1'), 'PNG の頭').toBe('PNG');
  let width = 0;
  let height = 0;
  let channels = 0;
  const data: Buffer[] = [];
  for (let at = 8; at < png.length; ) {
    const length = png.readUInt32BE(at);
    const type = png.subarray(at + 4, at + 8).toString('latin1');
    const chunk = png.subarray(at + 8, at + 8 + length);
    if (type === 'IHDR') {
      width = chunk.readUInt32BE(0);
      height = chunk.readUInt32BE(4);
      // 色の深さ 8 bit・色の型 2（RGB）か 6（RGBA）・interlace なし。
      expect([chunk[8], chunk[12]], 'PNG の色の深さと interlace').toEqual([8, 0]);
      channels = { 2: 3, 6: 4 }[chunk[9]] ?? 0;
      expect(channels, `PNG の色の型（${chunk[9]}）`).toBeGreaterThan(0);
    }
    if (type === 'IDAT') data.push(chunk);
    at += 12 + length;
  }
  const packed = inflateSync(Buffer.concat(data));
  const stride = width * channels;
  const pixels: [number, number, number][] = [];
  let above = Buffer.alloc(stride);
  for (let y = 0; y < height; y++) {
    const filter = packed[y * (stride + 1)];
    const row = Buffer.from(packed.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1)));
    // 行ごとの filter（0 なし・1 左・2 上・3 左と上の平均・4 Paeth）を戻す。
    for (let i = 0; i < stride; i++) {
      const left = i >= channels ? row[i - channels] : 0;
      const up = above[i];
      const corner = i >= channels ? above[i - channels] : 0;
      let predicted = 0;
      if (filter === 1) predicted = left;
      else if (filter === 2) predicted = up;
      else if (filter === 3) predicted = (left + up) >> 1;
      else if (filter === 4) {
        const p = left + up - corner;
        const [a, b, c] = [Math.abs(p - left), Math.abs(p - up), Math.abs(p - corner)];
        predicted = a <= b && a <= c ? left : b <= c ? up : corner;
      }
      row[i] = (row[i] + predicted) & 0xff;
    }
    for (let x = 0; x < stride; x += channels) pixels.push([row[x], row[x + 1], row[x + 2]]);
    above = row;
  }
  return { width, height, pixels };
}

/** 空間の地の色（crates/app/src/theme.rs の BG）。 */
export const SPACE_BG: [number, number, number] = [13, 16, 22];

/** 画面の字の色（crates/app/src/theme.rs の FG）。空間の原点の丸も、この色で塗る。 */
export const FG: [number, number, number] = [226, 232, 242];

/**
 * 画面の `data-probe`（時の窓の内の、いちばん手前に描いた点の中心。画面の点の単位の `x,y`）か、ほかの同じ形の印
 * （`data-probe-outside`。窓の外の点 など）の所の、写しの画素の色。
 * 点が本当に描かれたか（GPU の描きが何も出さなくても、ほかの印は替わらない）を、その画素が地の色でないことで見る。
 */
export async function probeColor(page: Page, marker = 'data-probe'): Promise<[number, number, number]> {
  return (await probeColors(page, marker, 0))[0];
}

/**
 * probeColor の印の所を中心に、上下左右に `reach` 画素ずつ広げた四角の、写しの画素の色（左上から行ごと）。
 * 点のカテゴリの散らしは見本の行を置いた時刻（10 分の枠）で決まるので、点の所の 1 画素に格子の線や落とし線が掛かるかは、
 * 試験を流した時刻で替わる。その時は、周りの画素で見る。
 */
export async function probeColors(page: Page, marker: string, reach: number): Promise<[number, number, number][]> {
  return colorsAt(page, await probeAt(page, marker), reach);
}

/** 印（`data-probe` と同じ形）の所。 */
export async function probeAt(page: Page, marker: string): Promise<[number, number]> {
  const probe = await body(page).getAttribute(marker);
  expect(probe, `${marker} が在る`).toMatch(/^\d+(\.\d+)?,\d+(\.\d+)?$/);
  return probe!.split(',').map(Number) as [number, number];
}

/** 画面の `at` を中心に、上下左右に `reach` 画素ずつ広げた四角の、写しの画素の色（左上から行ごと）。 */
export async function colorsAt(page: Page, [x, y]: [number, number], reach: number): Promise<[number, number, number][]> {
  const side = 2 * reach + 1;
  const clip = { x: Math.round(x) - reach, y: Math.round(y) - reach, width: side, height: side };
  return pngPixels(await page.screenshot({ clip })).pixels;
}

/** 空間の絵が、もう替わらなくなる（止まっている間に重ねる枚を描き終える）まで待つ。GPU の無い環境では、1 枚に長くかかる。 */
export async function settled(page: Page): Promise<void> {
  await expect(body(page)).toHaveAttribute('data-settled', 'true', { timeout: 60_000 });
}

/** `data-probe-color`（`data-probe` の点の、凡例の色）。 */
export async function probeLegend(page: Page): Promise<[number, number, number]> {
  const color = await body(page).getAttribute('data-probe-color');
  expect(color, 'data-probe-color が在る').toMatch(/^#[0-9a-f]{6}$/);
  return [1, 3, 5].map((at) => parseInt(color!.slice(at, at + 2), 16)) as [number, number, number];
}

/**
 * `data-probe` の点の中心の周り（上下左右に `reach` 画素ずつ）の画素のうち、凡例の色にいちばん近い物と、凡例の色。
 * 形（立体）の点を見る時に使う。立体は面ごとに向きが違い、灯りを映す向きの面は、凡例の色より白へ寄る（つや。
 * crates/app/src/light/lamp.wgsl の「色を読み違えない決まり」）。中心の 1 画素にどの面が掛かるかは点の画面の位置で替わり、
 * 位置は見本の行を置いた時（frame-stub.mjs が起きた時の UTC の時）からの散らしで決まるので、中心の 1 画素だけを見ると、
 * 流した時で落ちる（HEPTASCOPE-14）。周りの画素には灯りを映さない面も入るので、その面の色で見る。
 * 周りが点より広いと、隣の点の画素を選びうるので、中心の 1 画素が地の色でない（見ている点が中心を覆う）ことも、ここで見る。
 * `at` は、選んだ画素の中心からのずれ（`dx,dy`。誤りの字に出す）。
 */
export async function probeNearLegend(
  page: Page,
  reach: number,
): Promise<{ seen: [number, number, number]; legend: [number, number, number]; at: string }> {
  const legend = await probeLegend(page);
  const pixels = await probeColors(page, 'data-probe', reach);
  const side = 2 * reach + 1;
  const center = pixels[reach * side + reach];
  expect(colorGap(center, SPACE_BG), `点の中心の画素 ${center} と、地の色の差`).toBeGreaterThan(30);
  const k = pixels.reduce((best, c, i) => (colorGap(c, legend) < colorGap(pixels[best], legend) ? i : best), 0);
  return { seen: pixels[k], legend, at: `${(k % side) - reach},${Math.floor(k / side) - reach}` };
}

/** 2 つの色の、成分ごとの差のいちばん大きい物。 */
export function colorGap(a: [number, number, number], b: [number, number, number]): number {
  return Math.max(...a.map((v, i) => Math.abs(v - b[i])));
}
