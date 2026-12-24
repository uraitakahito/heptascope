// 灯りと材質: どこから、どれだけ光が来て、玉と床がどう返すか。光を当てる段は、みなこれを使う。
//
// 色を読み違えない決まり: 目に向いた面の明るさは、1（凡例の色）で頭打ちにする。描く段は、
// そこから面が灯りを映す割合（目に向いた所で 4%）を引き、映る灯りを足す。1 を越えるのは、映る灯り（つや）だけで、その分は
// 見せる段が白へ寄せる（色相は変えない）。
//
// 灯りは、床から見て真上に置く（箱を下から見上げる時は、上の面が床になり、灯りも裏返る）。

// 床の明るさ（光の量）。
const FLOOR = vec3<f32>(0.036, 0.043, 0.060);

// `hi` から `lo` へ下がるほど 1 に近づく、なめらかな坂。
fn fall(hi: f32, lo: f32, x: f32) -> f32 {
    return 1.0 - smoothstep(lo, hi, x);
}

// 面が向き `d` に見る、まわりの灯り: 真上の広い灯り・目の左上の四角い灯り・右の奥の縁の灯り・薄い空。`rough` は面の
// ざらつき（大きいほどぼける）。
fn lamps(d: vec3<f32>, rough: f32) -> vec3<f32> {
    let high = d.z * eye.room.w;
    let e = vec3<f32>(dot(d, eye.right.xyz), dot(d, eye.up.xyz), dot(d, eye.back.xyz));
    let k = 0.03 + rough * 0.6;
    let top = smoothstep(0.80 - k, 0.80 + k, high) * 2.2;
    let window = fall(0.24 + k, 0.24 - k, abs(e.x + 0.52)) * fall(0.34 + k, 0.34 - k, abs(e.y - 0.50)) * step(0.0, e.z) * 4.5;
    let rim = smoothstep(0.75 - k, 0.75 + k, e.x) * fall(0.6, -0.2, e.z) * 1.2;
    let sky = mix(0.012, 0.09, smoothstep(-0.3, 1.0, high));
    return vec3<f32>(1.0, 0.97, 0.92) * top
        + vec3<f32>(0.95, 0.98, 1.0) * window
        + vec3<f32>(0.55, 0.75, 1.0) * rim
        + vec3<f32>(0.75, 0.86, 1.0) * sky;
}

// 向き `n` の面が、自分の色を返す割合（1 で頭打ち）。`lit` は真上の灯りが当たる割合、`open` はまわりの開け具合（どちらも 0〜1）。
fn diffuse(n: vec3<f32>, lit: f32, open: f32) -> f32 {
    let key = max(dot(n, normalize(vec3<f32>(0.0, 0.0, eye.room.w) + eye.back.xyz * 0.35)), 0.0) * lit;
    let front = max(dot(n, normalize(to_world(vec3<f32>(-0.45, 0.45, 1.0)))), 0.0);
    return min(0.72 * mix(0.82, 1.0, open) + 0.22 * key + 0.80 * front, 1.0);
}

// 面が、まわりを鏡のように返す割合（浅い角度ほど強い）。`v` は面から目への向き。
fn mirror_share(n: vec3<f32>, v: vec3<f32>) -> f32 {
    return 0.04 + 0.96 * pow(1.0 - max(dot(n, v), 0.0), 5.0);
}

// 床の光を、箱から離れた所と、枠の端へ向けて消す（床が切れて見えない）。
fn floor_fade(p: vec3<f32>, px: vec2<f32>) -> f32 {
    let at = px / eye.size.xy;
    let edge = min(min(at.x, 1.0 - at.x) * 4.0, min(at.y * 4.0, (1.0 - at.y) * 5.0));
    return fall(1.8, 0.75, length(p.xy / eye.room.xy)) * smoothstep(0.0, 1.0, clamp(edge, 0.0, 1.0));
}

// 真上から見た高さの絵（top.wgsl）が写す、箱の中の幅（真ん中から端まで）。
const TOP_SPAN = 1.35;

// 位置 `xy` が、高さの絵のどこに在るか（0〜1）。
fn top_uv(xy: vec2<f32>) -> vec2<f32> {
    return xy / TOP_SPAN * vec2<f32>(0.5, -0.5) + 0.5;
}
