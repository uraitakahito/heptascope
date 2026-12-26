// 画面（WebAssembly）を起こす。heptascope.js と heptascope_bg.wasm は、画面の crate を build した物（ci/build-web.sh）。
// 起こす前に、画面の言語を決めて <html lang> に書く（決めはここの 1 か所だけ。画面は起きた時に <html lang> を読む）:
// URL の #lang=<id>（ja・en）があればそれ（同じ名が 2 度在れば後の物。読めない値は読み飛ばす）。無ければ、ブラウザの言語
// （navigator.language）の頭の言語の字（ja-JP の ja）が LANGS に在ればその言語、無ければ英語。
// 起こせなかった時（画面がまだ build されていない・ブラウザが WebAssembly を動かせない など）は、訳をその言語の字で出し、
// body の data-state を error にする。
import init, { WebHandle } from './heptascope.js';

// 言語の id と、起こせない時の字。画面の言語の表（crates/app/src/i18n.rs の langs!）と同じ言語を書く（言語を足す時は、
// ここにも 1 つずつ足す。crates/app/tests/locales.rs が照らす）。
const LANGS = ['ja', 'en'];
const CANNOT_START = { ja: '画面を起こせません', en: 'Cannot start the screen' };

function chooseLang(hash, browser) {
  let chosen = null;
  for (const pair of hash.replace(/^#/, '').split('&')) {
    const at = pair.indexOf('=');
    if (at >= 0 && pair.slice(0, at) === 'lang' && LANGS.includes(pair.slice(at + 1))) {
      chosen = pair.slice(at + 1);
    }
  }
  const primary = (browser ?? '').toLowerCase().split('-')[0];
  return chosen ?? (LANGS.includes(primary) ? primary : 'en');
}

const lang = chooseLang(location.hash, navigator.language);
document.documentElement.lang = lang;

const canvas = document.getElementById('screen');
try {
  await init();
  const handle = new WebHandle();
  await handle.start(canvas);
} catch (error) {
  console.error(error);
  canvas.hidden = true;
  const message = document.getElementById('message');
  message.textContent = `${CANNOT_START[lang]}: ${error?.message ?? error}`;
  message.hidden = false;
  document.body.dataset.state = 'error';
}
