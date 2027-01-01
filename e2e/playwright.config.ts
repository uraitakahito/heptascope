// 画面のブラウザの試験の設定。データソースの代わり（frame-stub.mjs。受け渡しの frame を返す）と、同じ commit の heptascope-server を、
// それぞれが自分で取った port（127.0.0.1:0）で起こして向ける。ほかのサービスも DB も要らない。
//   HEPTASCOPE_E2E_SERVER    起こす heptascope-server の binary（既定は ../target/debug/heptascope-server を cargo build してから）。
//                            画面を埋め込んだ物でなければならない（先に ci/build-web.sh を流す。tests/ready.setup.ts が /healthz で確かめる）
//   HEPTASCOPE_E2E_CHANNEL   この環境に入っているブラウザを使う時の名（chrome など）。無ければ Playwright の Chromium
// 見本の行は、frame-stub.mjs が、試験の「今」（下の NOW）から作る（パス /records と /records-configured。データソースの名は records。
// 数は tests/helpers.ts の SAMPLE）。
// heptascope は 6 つ起こす。どれも HEPTASCOPE_SOURCES の初めが records で、既定のデータソース（HEPTASCOPE_DEFAULT_SOURCE）は書かない
// （データソースが 2 つ以上の物は、#source も覚えたデータソースも無ければ選ぶ画面で開く）:
//   - 見本の /records に向けた物（baseURL。データソースは 1 つ。用語の項も値からの link も値の解説も無い）
//   - だれも待ち受けていない port（127.0.0.1:1）に向けた物（データソースに届かない時の画面を見る。tests/unreachable.spec.ts）
//   - 見本の /records-configured（列の用語の項・値からの link・値の解説を frame が持つ。行き先は起こさない）に向けた物
//     （tests/notes.spec.ts・tests/terms.spec.ts・tests/links.spec.ts）
//   - records に続けて、使用量でない形のデータソース（frame-stub.mjs のパス /。名は e2e。前の名 e2e-old を HEPTASCOPE_SOURCE_ALIASES に）を
//     書いた物（tests/sources.spec.ts）
//   - records に続けて、frame-stub.mjs の 2 つのデータソース（e2e と tracker。tracker の表が、e2e の usage の表との結びを述べる）を
//     書いた物（tests/joins.spec.ts）
//   - records に続けて、frame-stub.mjs のページで返す 4 つのデータソース（pages・pages-slow・pages-broken・source-cut）を書いた物
//     （tests/read-limit.spec.ts。画面は #source=<名> で開く）
import { defineConfig } from '@playwright/test';

// port は、server が 127.0.0.1:0 で待ち受けて自分で取り、起きた行（listen=127.0.0.1:<port>）で知らせる。webServer の wait が
// その行から port を読み、環境変数（名は wait の組の名を大文字にした物）に置く。後に起こす server と、試験を流す worker は、
// その環境変数を読む（webServer は並びの順に 1 つずつ起き、worker はみな起きた後に起きる）。
// 試験の側で空いた port を取って放してから渡すと、渡すまでの間に、ほかの物に同じ port が渡ることがある（t-x36a）。
// port の後に、空白か行の終わりが要る（届きかけの行の頭の数字だけを port と読まないため）。
const listening = (name: string) => ({ stdout: new RegExp(` listen=127\\.0\\.0\\.1:(?<${name}>[1-9][0-9]*)\\s`) });
// だれも待ち受けていない port。番号 1 は、OS が 127.0.0.1:0 で渡す帯の外なので、並ぶ物に取られない（AI-56）。
const nowhere = 'http://127.0.0.1:1';
const server = process.env.HEPTASCOPE_E2E_SERVER;
// 試験の「今」。データソースの代わり（FRAME_STUB_NOW）と、どの試験のブラウザの時計（tests/helpers.ts の test）と、試験の側の時刻
// （tests/helpers.ts の NOW）を、みなこの時刻から作る。画面は点のまとめの鍵の時刻（10 分の枠）から点のずらしを決めるので、本当の今で
// 流すと、見本の行の時刻が UTC の時ごとに替わり、点の置き場が時ごとに引き直しになって、写しの画素を見る試験（tests/light.spec.ts・
// tests/shape.spec.ts）が時によって落ちた（2026-12-30 の 19 時台の UTC）。既定は、どの試験も通ると確かめた時刻。替えたら、e2e をみな流す。
// 環境変数 HEPTASCOPE_E2E_NOW（RFC 3339）で替えられる（worker も、この file を読んで同じ値を持つ）。
process.env.HEPTASCOPE_E2E_NOW ??= '2026-12-30T18:45:00Z';
const NOW = process.env.HEPTASCOPE_E2E_NOW;
const build = server ? `exec "${server}"` : 'cargo build --locked --bin heptascope-server && exec ../target/debug/heptascope-server';

// データソースの代わり（frame-stub.mjs）のパスの URL（port は、起こす時の shell が読む）。
const stub = (path: string) => `http://127.0.0.1:$HEPTASCOPE_E2E_FRAME_STUB_PORT${path}`;
// heptascope-server を起こす命令（HEPTASCOPE_SOURCES に、名=URL を並びの順に書く。既定のデータソースは書かない）。先に起きた物の port
// （wait が置いた環境変数）は、起こす時の shell が読む。heptascope-server は、取った port を自分で起きた行に出す。
const heptascope = (sources: string[], more: Record<string, string> = {}) =>
  [`export HEPTASCOPE_SOURCES="${sources.join(',')}"`, ...Object.entries(more).map(([name, value]) => `export ${name}="${value}"`), build].join(' && ');

export default defineConfig({
  testDir: 'tests',
  // 見本の行を数える試験があるので、1 本ずつ順に流す。
  fullyParallel: false,
  workers: 1,
  // やり直さない（時々落ちる試験を隠さない）。
  retries: 0,
  forbidOnly: !!process.env.CI,
  outputDir: 'test-results',
  // 画面の印（data- の欄）を待つ長さ。既定の 5 秒だと、CI の runner で wasm（8 MB 近い）を読んで起きるまでの余裕が小さい。
  expect: { timeout: 15_000 },
  reporter: process.env.CI ? [['list'], ['html', { open: 'never', outputFolder: 'playwright-report' }]] : 'list',
  use: {
    // main の process で読む時は、まだ port が無い（使うのは、port を受けた後に起きる worker）。
    baseURL: `http://127.0.0.1:${process.env.HEPTASCOPE_E2E_PORT}`,
    channel: process.env.HEPTASCOPE_E2E_CHANNEL,
    timezoneId: 'Asia/Tokyo',
    locale: 'ja-JP',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  projects: [
    { name: 'ready', testMatch: /ready\.setup\.ts/ },
    { name: 'chromium', testMatch: /\.spec\.ts/, dependencies: ['ready'] },
  ],
  webServer: [
    {
      // データソースの代わり（受け渡しの frame を返す。使用量の見本の records と、使用量でない形の e2e と、課題の tracker）。
      command: 'exec node frame-stub.mjs',
      env: { FRAME_STUB_LISTEN: '127.0.0.1:0', FRAME_STUB_NOW: NOW },
      wait: listening('heptascope_e2e_frame_stub_port'),
      timeout: 60_000,
      reuseExistingServer: false,
    },
    {
      // 見本を読む heptascope（baseURL。データソースは records の 1 つ）。
      command: heptascope([`records=${stub('/records')}`]),
      env: { HEPTASCOPE_LISTEN: '127.0.0.1:0' },
      wait: listening('heptascope_e2e_port'),
      // cargo build の分も待つ。
      timeout: 600_000,
      reuseExistingServer: false,
    },
    {
      // データソースに届かない heptascope（/healthz は、呼ぶ先に依らずに答える）。
      command: heptascope([`records=${nowhere}/records`]),
      env: { HEPTASCOPE_LISTEN: '127.0.0.1:0' },
      wait: listening('heptascope_e2e_down_port'),
      timeout: 600_000,
      reuseExistingServer: false,
    },
    {
      // 用語の項・値からの link・値の解説を持つ見本を読む heptascope。
      command: heptascope([`records=${stub('/records-configured')}`]),
      env: { HEPTASCOPE_LISTEN: '127.0.0.1:0' },
      wait: listening('heptascope_e2e_configured_port'),
      timeout: 600_000,
      reuseExistingServer: false,
    },
    {
      // データソースを 2 つ（見本の records と、frame-stub のパス / の e2e）設定した heptascope（データソースが 2 つなので、画面は左の盤に
      // データソースの切り替えを出す）。前の名 e2e-old は、画面が e2e に読み替える（HEPTASCOPE_SOURCE_ALIASES）。
      command: heptascope([`records=${stub('/records')}`, `e2e=${stub('/')}`], { HEPTASCOPE_SOURCE_ALIASES: 'e2e-old=e2e' }),
      env: { HEPTASCOPE_LISTEN: '127.0.0.1:0' },
      wait: listening('heptascope_e2e_sources_port'),
      timeout: 600_000,
      reuseExistingServer: false,
    },
    {
      // データソースを 3 つ（見本の records と、frame-stub のパス / の e2e と、/tracker の tracker）設定した heptascope（tracker の表が
      // 結びを述べるので、画面は左の盤に点の種類の段を出す。データソースをまたぐ結び）。
      command: heptascope([`records=${stub('/records')}`, `e2e=${stub('/')}`, `tracker=${stub('/tracker')}`]),
      env: { HEPTASCOPE_LISTEN: '127.0.0.1:0' },
      wait: listening('heptascope_e2e_joins_port'),
      timeout: 600_000,
      reuseExistingServer: false,
    },
    {
      // ページで返すデータソースを 4 つ（heptascope の上限を越えるページの pages・続きの遅い pages-slow・続きの途中で 502 を返す
      // pages-broken・データソースが自分で切る source-cut）、records に続けて設定した heptascope（読む量の「止める／止めない」）。
      command: heptascope([
        `records=${stub('/records')}`,
        `pages=${stub('/pages')}`,
        `pages-slow=${stub('/pages-slow')}`,
        `pages-broken=${stub('/pages-broken')}`,
        `source-cut=${stub('/source-cut')}`,
      ]),
      env: { HEPTASCOPE_LISTEN: '127.0.0.1:0' },
      wait: listening('heptascope_e2e_pages_port'),
      timeout: 600_000,
      reuseExistingServer: false,
    },
  ],
});
