#!/usr/bin/env node
// 空間の絵が「読めるか」と「速いか」を、本物の画面で測る。CI では流さない（GPU の在る環境で、手で流す）。
//
//   node ci/measure-space.mjs look  <heptascope の URL> [--draw full] [--days 1,31] [--ramp <数の列>] [--name <カテゴリの列>]
//   node ci/measure-space.mjs floor <heptascope の URL> [--draw full] [--source <名>] [--views 低1,低31]
//   node ci/measure-space.mjs speed <heptascope の URL> [--draw full] [--days 1,31] [--webgl2] [--play] [--fps]
//
// 要る物: 環境変数 CDP に、遠隔操作の口を開けた Chrome の URL（例 http://127.0.0.1:9222）。WebGPU を使うので、headless なら
// --enable-unsafe-webgpu --hide-scrollbars --window-size=1440,900 --force-device-scale-factor=2 も付けて起こす（終わりの旗が無いと、
// 絵が半分の細かさになり、値が替わる）。
//
// look が測る物（目は 1 つに決めてある。割合は、どれも小さいほどよい）:
//   - 色: 20 画素以上見える点ごとに、画素の色の真ん中が凡例のどこに読めるか。連なる色は、正しい所から 1 割を越えてずれる点の割合。
//     カテゴリの色は、違う名に読める点の割合。
//   - 境目: 似た色の点が重なる境目のうち、見分けにくい（色の段差が OKLab で 0.04 未満）所の割合。
//   - 足元: 床の影の縁のうち、見分けにくい（同じく 0.04 未満）所の割合。
// floor が測る物（床が点より目立たないか。目の向きと期間の組 VIEWS ごと。どれも小さいほどよい。軸の字と矢は除く）:
//   - 床の明るさの平均と、明るい方から 1% の所の明るさ（L*。黒 0・白 100）。眩しさは平均に出ないので、1% の方を見る。
//   - 点の明るさの真ん中より明るい、床の画素の割合。
//   きれいな描き方で上限（MOST）を越えた組が在れば、印を付けて終了コード 1 で終わる。
//   正解の絵（点の番号・光を当てない色・床の影の印）は、画面が WebGPU に渡す shader の終わりを、この道具がブラウザの中で差し替えて撮る
//   （画面のコードには、測りのための物を入れない）。差し替える所の字が変わると、道具が止まって知らせる。
// speed が測る物: 目を回す（--play なら再生する）間の、コマの間隔・描く命令を出してから GPU が終えるまで・画面の CPU の時間と、
//   GPU に持たせた絵と buffer の量。--fps なら、描く速さの板を開いて測る（板の有る無しで速さが替わらないかを見る。板の GPU の長さ
//   `data-gpu-ms` も出す）。
import { inflateSync } from 'node:zlib';

const [what, base, ...rest] = process.argv.slice(2);
const option = (name, fallback) => {
  const at = rest.indexOf(`--${name}`);
  return at < 0 ? fallback : (rest[at + 1] ?? '');
};
if (!['look', 'floor', 'speed'].includes(what) || !base || !process.env.CDP) {
  console.error('使い方: CDP=<Chrome の URL> node ci/measure-space.mjs look|floor|speed <heptascope の URL> [--draw full] [--days 1,31] …');
  process.exit(2);
}
const draw = option('draw', 'full');
const days = option('days', '1,31').split(',');
const EYE = '-0.62,0.42,4.9';
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

// ---- ブラウザ ----

/** 画面が読み込まれる前に、ページの中で動く: shader の差し替えと、描く命令・GPU の量の数え。 */
function inPage(patches, webgl2) {
  if (webgl2) Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined });
  const seen = (window.measured = { problems: [], patched: 0, on: false, gaps: [], cpu: [], gpu: [], bytes: 0, last: 0 });
  const size = (d) => {
    const [w, h = 1, n = 1] = Symbol.iterator in d.size ? d.size : [d.size.width, d.size.height, d.size.depthOrArrayLayers];
    return w * h * n * (d.sampleCount ?? 1) * ({ rgba16float: 8, r8unorm: 1, rgba32float: 16 }[d.format] ?? 4);
  };
  if (window.GPUDevice) {
    const wrap = (name, amount) => {
      const make = GPUDevice.prototype[name];
      GPUDevice.prototype[name] = function (d) {
        const made = make.call(this, d);
        const bytes = amount(d);
        seen.bytes += bytes;
        const destroy = made.destroy;
        made.destroy = function () {
          if (made.destroy !== destroy) seen.bytes -= bytes;
          made.destroy = destroy;
          return destroy.call(this);
        };
        return made;
      };
    };
    wrap('createTexture', size);
    wrap('createBuffer', (d) => d.size);
    const make = GPUDevice.prototype.createShaderModule;
    GPUDevice.prototype.createShaderModule = function (d) {
      this.onuncapturederror ??= (e) => seen.problems.push(e.error.message);
      let code = d.code;
      for (const { has, from, to } of patches) {
        if (!code.includes(has)) continue;
        if (code.split(from).length !== 2) seen.problems.push(`差し替える所が 1 つでない: ${from}`);
        code = code.replace(from, () => to);
        seen.patched++;
      }
      return make.call(this, { ...d, code });
    };
    const submit = GPUQueue.prototype.submit;
    GPUQueue.prototype.submit = function (list) {
      submit.call(this, list);
      const at = (seen.last = performance.now());
      if (seen.on) void this.onSubmittedWorkDone().then(() => seen.gpu.push(performance.now() - at));
    };
  }
  const request = window.requestAnimationFrame.bind(window);
  let before = 0;
  window.requestAnimationFrame = (f) =>
    request((t) => {
      const at = performance.now();
      f(t);
      if (seen.on) {
        seen.cpu.push(performance.now() - at);
        if (before && t > before) seen.gaps.push(t - before);
      }
      before = t;
    });
}

/** 画面を開いて `use` に渡し、閉じる。 */
async function open(hash, { patches = [], webgl2 = false, width = 1440, height = 900, eye = EYE }, use) {
  const tab = await (await fetch(`${process.env.CDP}/json/new?about:blank`, { method: 'PUT' })).json();
  const socket = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((done) => (socket.onopen = done));
  const waiting = new Map();
  socket.onmessage = ({ data }) => {
    const answer = JSON.parse(data);
    waiting.get(answer.id)?.(answer.result);
    waiting.delete(answer.id);
  };
  const call = (method, params = {}) =>
    new Promise((done) => {
      const id = waiting.size + Math.floor(Math.random() * 1e9);
      waiting.set(id, done);
      socket.send(JSON.stringify({ id, method, params }));
    });
  const run = async (expression) => (await call('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true })).result.value;
  try {
    await call('Page.enable');
    await call('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 2, mobile: false });
    await call('Page.addScriptToEvaluateOnNewDocument', { source: `(${inPage})(${JSON.stringify(patches)}, ${webgl2})` });
    await call('Page.navigate', { url: `${base.replace(/\/$/, '')}/#view=space&eye=${eye}&${hash}` });
    for (let i = 0; (await run('document.body?.dataset.state')) !== 'ready'; i++) {
      if (i > 300) throw new Error(`画面が行を出さない: ${hash}`);
      await sleep(100);
    }
    await sleep(3000);
    const page = JSON.parse(await run('JSON.stringify({ ...document.body.dataset })'));
    if (page.draw !== hash.match(/draw=(\w+)/)[1]) throw new Error(`描き方が ${page.draw} になっている（求めたのは ${hash}）`);
    const done = await use({ call, run, page, width, height });
    const problems = await run('measured.problems.join("\\n")');
    if (problems) throw new Error(problems);
    if (patches.length && (await run('measured.patched')) < patches.length) throw new Error('差し替える shader が見つからない');
    return done;
  } finally {
    socket.close();
    await fetch(`${process.env.CDP}/json/close/${tab.id}`);
  }
}

// ---- 絵 ----

/** PNG（8 bit の RGB か RGBA）を、RGB の並びにする。 */
function pixels(png) {
  const parts = [];
  let width = 0;
  let step = 3;
  for (let at = 8; at < png.length; at += 12 + png.readUInt32BE(at)) {
    const type = png.toString('latin1', at + 4, at + 8);
    const chunk = png.subarray(at + 8, at + 8 + png.readUInt32BE(at));
    if (type === 'IHDR') [width, step] = [chunk.readUInt32BE(0), chunk[9] === 6 ? 4 : 3];
    if (type === 'IDAT') parts.push(chunk);
  }
  const raw = inflateSync(Buffer.concat(parts));
  const line = width * step;
  const height = raw.length / (line + 1);
  const data = new Uint8Array(line * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (line + 1)];
    for (let x = 0; x < line; x++) {
      const a = x < step ? 0 : data[y * line + x - step];
      const b = y ? data[(y - 1) * line + x] : 0;
      const c = x < step || !y ? 0 : data[(y - 1) * line + x - step];
      const [da, db, dc] = [Math.abs(b - c), Math.abs(a - c), Math.abs(a + b - 2 * c)];
      const paeth = da <= db && da <= dc ? a : db <= dc ? b : c;
      data[y * line + x] = raw[y * (line + 1) + 1 + x] + [0, a, b, (a + b) >> 1, paeth][filter];
    }
  }
  return { width, height, at: (i) => [data[i * step], data[i * step + 1], data[i * step + 2]] };
}

/** いま測っている期間の、行と点の数。撮る間に行が増えると、比べる絵の点がずれるので、替わったら止める。 */
let counted;

/** 空間の図の所を撮る（左の盤と、上と下の帯を外した所）。 */
const shoot = (hash, patches, eye) =>
  open(hash, { patches, eye }, async ({ call, page, width, height }) => {
    const now = `${page.rows} 行・${page.points} 点`;
    if (now !== (counted ??= now)) throw new Error(`測る間に行が替わった（${counted} → ${now}）。行の増えないデータソースで測り直す`);
    const clip = { x: 240, y: 116, width: width - 480, height: height - 240, scale: 1 };
    return pixels(Buffer.from((await call('Page.captureScreenshot', { format: 'png', clip })).data, 'base64'));
  });

/** OKLab（色の差が、目の感じる差に近い数）。 */
const cache = new Map();
function lab([r, g, b]) {
  const key = (r << 16) | (g << 8) | b;
  let value = cache.get(key);
  if (!value) {
    const [x, y, z] = [r, g, b].map((v) => (v / 255 < 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
    const l = Math.cbrt(0.4122214708 * x + 0.5363325363 * y + 0.0514459929 * z);
    const m = Math.cbrt(0.2119034982 * x + 0.6806995451 * y + 0.1073969566 * z);
    const s = Math.cbrt(0.0883024619 * x + 0.2817188376 * y + 0.6299787005 * z);
    value = [
      0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
      1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
      0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
    ];
    cache.set(key, value);
  }
  return value;
}
const gap = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
const middle = (list) => [...list].sort((a, b) => a - b)[list.length >> 1];
const percent = (list, bad) => (100 * list.filter(bad).length) / Math.max(list.length, 1);

// 凡例の色: 連なる色とカテゴリの色（crates/core/src/view.rs の ramp・PALETTE と同じ）。
const STOPS = [[40, 60, 160], [40, 170, 220], [80, 220, 150], [250, 210, 70], [255, 100, 70]];
const RAMP = Array.from({ length: 201 }, (_, i) => {
  const k = Math.min(Math.floor(i / 50), 3);
  return STOPS[k].map((v, c) => v + ((STOPS[k + 1][c] - v) * (i - 50 * k)) / 50);
}).map(lab);
const NAMES = [[86, 168, 255], [255, 122, 89], [64, 214, 160], [246, 196, 68], [190, 132, 255], [255, 110, 180], [120, 220, 232]].map(lab);
const nearest = (color, legend) => legend.reduce((best, c, i) => (gap(color, c) < gap(color, legend[best]) ? i : best), 0);

// ---- 正解の絵（shader の差し替え） ----

const RAW = {
  has: 'fn fs_show(',
  from: 'fn shown(i: Full) -> vec4<f32> {',
  to: 'fn shown(i: Full) -> vec4<f32> {\n    if (true) { return vec4<f32>(textureLoad(image, vec2<i32>(i.uv * eye.size.xy), 0).rgb, 1.0); }',
};
const STILL = { has: 'fn fs_shape(', from: 'if (n < 0.5) {', to: 'if (true) {' };
const light = (body) => ({
  has: 'fn fs_full(',
  from: 'fn fs_full(i: Full) -> @location(0) vec4<f32> {',
  to: `fn fs_full(i: Full) -> @location(0) vec4<f32> {\n    if (true) { let at = vec2<i32>(i.pos.xy); let distance = textureLoad(distances, at, 0).x; ${body} }`,
});
const NO_LINE = { has: 'fn fs_line(', from: 'return i.light *', to: 'return 0.0 * i.light *' };
const NO_GLASS = { has: 'fn fs_glass(', from: 'return Glass(vec4<f32>(light, 0.0)', to: 'return Glass(vec4<f32>(0.0 * light, 0.0)' };
const PLAIN = [RAW, STILL, NO_LINE, NO_GLASS];
/** 光を当てない色。 */
const TRUTH = [...PLAIN, light('return vec4<f32>(textureLoad(colors, at, 0).rgb, 1.0);')];
/** 点の番号（赤と緑に 8 bit ずつ、青は 1。軸の字などが重なった画素は、青が 1 でなくなる）。 */
const NUMBERS = [
  ...TRUTH,
  { has: 'fn fs_shape(', from: 'fn vs_shape(', to: 'fn vs_shape(\n    @builtin(instance_index) k: u32,' },
  {
    has: 'fn fs_shape(',
    from: 'return quad(v, center, radius, color);',
    to: 'return quad(v, center, radius, vec4<f32>(f32(k & 255u) / 255.0, f32(k >> 8u) / 255.0, 1.0, color.a));',
  },
];
/** 箱の床: 緑が 1。灯りが当たれば赤も 1。点は青。 */
const FLOOR = [
  ...PLAIN,
  light(`let t = floor_at(ray(i.pos.xy)); let p = eye.place.xyz + ray(i.pos.xy) * t;
    if (distance > 0.0 || t < 0.0 || any(abs(p.xy) > eye.room.xy)) { return vec4<f32>(0.0, 0.0, 1.0, 1.0); }
    return vec4<f32>(sharp_light(p, 0.004), 1.0, 0.0, 1.0);`),
];

// ---- 読めるか ----

/** 点ごとに見えている画素（20 以上）を集める。 */
function balls(numbers) {
  const found = new Map();
  for (let i = 0; i < numbers.width * numbers.height; i++) {
    const [r, g, b] = numbers.at(i);
    if (b > 250) (found.get(r + 256 * g) ?? found.set(r + 256 * g, []).get(r + 256 * g)).push(i);
  }
  return [...found.values()].filter((list) => list.length >= 20);
}

/** 縦と横の線ごとに、`look(画素の番号を返す関数, 長さ)` を呼ぶ。 */
function lines({ width, height }, look) {
  for (let y = 0; y < height; y++) look((x) => y * width + x, width);
  for (let x = 0; x < width; x++) look((y) => y * width + x, height);
}

/** 似た色の点が重なる境目ごとの、境目のまわりの色の段差（両側の地の色をつないだ坂からの、いちばん大きい離れ）。 */
function borders(numbers, truth, seen) {
  const steps = [];
  const id = (i) => {
    const [r, g, b] = numbers.at(i);
    return b > 250 ? r + 256 * g : -1;
  };
  lines(numbers, (at, length) => {
    const ids = Array.from({ length }, (_, x) => id(at(x)));
    for (let x = 9; x < length - 10; x++) {
      if (ids[x] < 0 || ids[x + 1] < 0 || ids[x] === ids[x + 1]) continue;
      // 両側とも、9 画素つづけて同じ点で、光を当てる前の色が近い所だけ。
      const same = Array.from({ length: 9 }, (_, j) => ids[x - j] === ids[x] && ids[x + 1 + j] === ids[x + 1]).every(Boolean);
      if (!same || gap(lab(truth.at(at(x - 7))), lab(truth.at(at(x + 8)))) >= 0.04) continue;
      const [p, q] = [lab(seen.at(at(x - 8))), lab(seen.at(at(x + 8)))];
      const off = (j) => gap(lab(seen.at(at(x - 5 + j))), p.map((v, c) => v + ((q[c] - v) * j) / 11));
      steps.push(Math.max(...Array.from({ length: 12 }, (_, j) => off(j))));
    }
  });
  return steps;
}

/** 床の影の縁ごとの、両側（3〜7 画素）の色の段差。 */
function feet(floor, seen) {
  const steps = [];
  lines(floor, (at, length) => {
    const kinds = Array.from({ length }, (_, x) => {
      const [r, g, b] = floor.at(at(x));
      return g > 250 && b < 5 ? (r > 250 ? 1 : r < 5 ? -1 : 0) : 0;
    });
    const side = (x, way, kind) => [2, 3, 4, 5, 6, 7].every((j) => kinds[x + way * j] === kind);
    const edge = (x) => [1, -1].some((kind) => side(x, -1, kind) && side(x, 1, -kind));
    const color = (x, way) => [0, 1, 2].map((c) => middle([3, 4, 5, 6, 7].map((j) => lab(seen.at(at(x + way * j)))[c])));
    for (let x = 9; x < length - 9; x++) if (edge(x) && !edge(x + 1)) steps.push(gap(color(x, -1), color(x, 1)));
  });
  return steps;
}

async function look() {
  const [ramp, name] = [option('ramp'), option('name')];
  for (const day of days) {
    const plain = `days=${day}`;
    const say = [`${day} 日・draw=${draw}`];
    counted = undefined;
    for (const [column, legend] of [[ramp, RAMP], [name, NAMES]]) {
      if (column === undefined) continue;
      const hash = `${plain}&color=${column}`;
      const numbers = await shoot(`${hash}&draw=full`, NUMBERS);
      const truth = await shoot(`${hash}&draw=full`, TRUTH);
      const seen = await shoot(`${hash}&draw=${draw}`);
      const read = (list, image) => list.map((i) => nearest(lab(image.at(i)), legend));
      const often = (list) => {
        const counts = new Map();
        for (const k of list) counts.set(k, (counts.get(k) ?? 0) + 1);
        return [...counts].sort((a, b) => b[1] - a[1])[0][0];
      };
      const off = balls(numbers).map((list) =>
        legend === RAMP
          ? Math.abs(middle(read(list, seen)) - middle(read(list, truth))) / 200
          : Number(often(read(list, seen)) !== often(read(list, truth))),
      );
      if (legend === RAMP) {
        say.push(`連なる色のずれの真ん中 ${(100 * middle(off)).toFixed(1)}%・1 割を越える点 ${percent(off, (x) => x > 0.1).toFixed(1)}%（点 ${off.length}）`);
        const steps = borders(numbers, truth, seen);
        say.push(`見分けにくい境目 ${percent(steps, (x) => x < 0.04).toFixed(1)}%（${steps.length} か所）`);
      } else {
        say.push(`名を取り違える点 ${percent(off, Boolean).toFixed(2)}%（点 ${off.length}）`);
      }
    }
    const color = ramp === undefined ? '' : `&color=${ramp}`;
    const steps = feet(await shoot(`${plain}${color}&draw=full`, FLOOR), await shoot(`${plain}${color}&draw=${draw}`));
    say.push(`見分けにくい足元の縁 ${percent(steps, (x) => x < 0.04).toFixed(1)}%（${steps.length} か所）`);
    say[0] += `（${counted}・${new Date().toISOString()}）`;
    console.log(say.join('\n  '));
  }
}

// ---- 床が点より目立たないか ----

/** 床の明るさを測る、期間（日）と目の組。低いほど、床を浅い角度で見る。 */
const VIEWS = {
  初め1: [1, '-0.62,0.42,6.60'], 初め7: [7, '-0.62,0.42,6.60'], 初め31: [31, '-0.62,0.42,6.60'],
  低1: [1, '-0.62,0.12,4.90'], 低7: [7, '-0.62,0.12,4.90'], 低31: [31, '-0.62,0.12,4.90'],
  寄1: [1, '-0.62,0.42,4.90'], 寄31: [31, '-0.62,0.42,4.90'], 中1: [1, '-0.62,0.25,4.90'],
  真上1: [1, '-0.62,1.30,4.90'], 真上31: [31, '-0.62,1.30,4.90'], 反対低1: [1, '2.40,0.12,4.90'],
};
/** 点は赤、床（箱から離れて消える所を除く）は緑。 */
const KINDS = [
  RAW, NO_LINE, NO_GLASS,
  light(`if (distance > 0.0) { return vec4<f32>(1.0, 0.0, 0.0, 1.0); }
    let t = floor_at(ray(i.pos.xy)); if (t < 0.0) { return vec4<f32>(0.0, 0.0, 0.0, 1.0); }
    return vec4<f32>(0.0, step(0.1, floor_fade(eye.place.xyz + ray(i.pos.xy) * t, i.pos.xy)), 0.0, 1.0);`),
];
/** 点・床の光・落とし線・にじみを消した絵（明るい物は、軸の字と矢だけになる）。 */
const NO_FLOOR = [
  NO_LINE, NO_GLASS, light('return vec4<f32>(0.0);'),
  { has: 'fn fs_show(', from: 'uv, 0.0).rgb * 0.6', to: 'uv, 0.0).rgb * 0.0' },
];

/** 床の明るさの上限（docs/src/development.md の「空間の絵を測る」）: 明るい方から 1% の所の明るさと、点より明るい床の割合（%）。 */
const MOST = { bright: 58, over: 0.15 };

/** 明るさ（L*。黒 0・白 100）。 */
function lightness(color) {
  const [r, g, b] = color.map((v) => (v / 255 < 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
  const y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  return y > 0.008856 ? 116 * Math.cbrt(y) - 16 : 903.3 * y;
}

async function floor() {
  const [source, views] = [option('source'), option('views', Object.keys(VIEWS).join(',')).split(',')];
  for (const view of views) {
    const [day, eye] = VIEWS[view];
    const hash = `days=${day}${source === undefined ? '' : `&source=${source}`}`;
    counted = undefined;
    const kinds = await shoot(`${hash}&draw=full`, KINDS, eye);
    const marks = await shoot(`${hash}&draw=full`, NO_FLOOR, eye);
    const seen = await shoot(`${hash}&draw=${draw}`, [], eye);
    const { width, height } = seen;
    const hidden = new Uint8Array(width * height);
    for (let i = 0; i < hidden.length; i++) {
      if (lightness(marks.at(i)) <= 50) continue;
      for (let y = -2; y <= 2; y++) hidden.fill(1, Math.max(i + y * width - 2, 0), Math.max(i + y * width + 3, 0));
    }
    const [ball, ground] = [[], []];
    for (let i = 0; i < hidden.length; i++) {
      const [r, g] = kinds.at(i);
      if (r === 255 && g === 0) ball.push(lightness(seen.at(i)));
      else if (r === 0 && g === 255 && !hidden[i]) ground.push(lightness(seen.at(i)));
    }
    if (!ground.length || !ball.length) throw new Error(`床か点が写っていない（${view}・${counted}）`);
    const sorted = ground.sort((a, b) => a - b);
    const line = middle(ball);
    const [bright, over] = [sorted[Math.floor(sorted.length * 0.99)], percent(sorted, (x) => x > line)];
    const bad = draw === 'full' && (bright > MOST.bright || over > MOST.over);
    if (bad) process.exitCode = 1;
    console.log(
      `${view}（${counted}）・draw=${draw}: 床の平均 ${(sorted.reduce((a, b) => a + b, 0) / sorted.length).toFixed(1)}・` +
        `明るい方から 1% ${bright.toFixed(1)}・点の真ん中（${line.toFixed(1)}）より明るい床 ${over.toFixed(3)}%${bad ? '（上限を越えた）' : ''}`,
    );
  }
}

// ---- 速いか ----

async function speed() {
  const [webgl2, play, fps] = [rest.includes('--webgl2'), rest.includes('--play'), rest.includes('--fps')];
  for (const day of days) {
    const hash = `days=${day}&draw=${draw}${play ? '&play=1' : ''}${fps ? '&fps=1' : ''}`;
    // 4K の画面を、2 倍の細かさで使う大きさ。
    await open(hash, { webgl2, width: 1920, height: 960 }, async ({ call, run, page, width, height }) => {
      const mouse = (type, x, buttons) =>
        call('Input.dispatchMouseEvent', { type, x, y: height * 0.4, button: 'left', buttons, clickCount: type === 'mouseMoved' ? 0 : 1 });
      const frame = () => run('new Promise((done) => requestAnimationFrame(() => done(1)))');
      if (!play) await mouse('mousePressed', width / 2, 1);
      await run('measured.on = true');
      for (let i = 0; i < 240; i++) {
        if (!play) await mouse('mouseMoved', width / 2 + 1.5 * (i % 200 < 100 ? i % 100 : 100 - (i % 100)), 1);
        await frame();
      }
      await run('measured.on = false; measured.up = performance.now()');
      if (!play) await mouse('mouseReleased', width / 2, 0);
      const pair = (list) => {
        const sorted = list.slice(5).sort((a, b) => a - b);
        return sorted.length ? `${sorted[sorted.length >> 1].toFixed(1)}（遅い方の 5% は ${sorted[Math.floor(sorted.length * 0.95)].toFixed(1)}）` : '測れない';
      };
      const seen = JSON.parse(await run('JSON.stringify(measured)'));
      const gauge = fps ? await run('document.body.dataset.gpuMs') : '';
      await sleep(3000);
      const settle = await run('measured.last - measured.up');
      console.log(
        [
          `${day} 日（${page.points} 点）・draw=${draw}・${webgl2 ? 'WebGL2' : 'WebGPU'}・${play ? '再生' : '回す'}・板 ${fps ? 'あり' : 'なし'}（ミリ秒）`,
          `コマの間隔 ${pair(seen.gaps)}`,
          `GPU が終えるまで ${pair(seen.gpu)}`,
          `画面の CPU ${pair(seen.cpu)}`,
          webgl2 ? 'GPU に持たせた量 測れない' : `GPU に持たせた量 ${(seen.bytes / 1e6).toFixed(0)} MB`,
          `止めてから描き終わるまで ${play || webgl2 ? '測れない' : settle.toFixed(0)}`,
          ...(fps ? [`板の GPU（点） ${gauge || 'まだ'}`] : []),
        ].join('\n  '),
      );
    });
  }
}

await { look, floor, speed }[what]();
