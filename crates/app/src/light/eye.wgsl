// どの段も使う物: 毎枚送る値と、点を写す・画素を読む計算。
//
// 位置と向きは世界（箱の中）の物。`matrix` は芯の目の行列（行ごとの配列）なので、列ごとに読む mat4x4 では左から掛ける
// （CPU の写しと同じ値になり、指の当たり・枠・軸と同じ所に点が写る）。

// 並びは light.rs の Eye と同じ。
struct Eye {
    matrix: mat4x4<f32>,
    // 目から見た右・上・手前（長さ 1）。`right.w` は、目の距離の所での、画面の 1 点の長さ。
    right: vec4<f32>,
    up: vec4<f32>,
    back: vec4<f32>,
    // 目の位置と、写す深さの手前の限り。
    place: vec4<f32>,
    // 箱の半分の幅（3 つの軸）と、床が箱の下の面なら 1、上の面（箱を下から見上げる時）なら -1。
    room: vec4<f32>,
    // 描く枠の幅と高さ（画素）・画面の 1 点の画素の数・止まってから何枚目か（動いている間は 0）。
    size: vec4<f32>,
    // 時の窓の始めと終わり（期間の初めからの秒）・窓が在れば 1・使わない。
    window: vec4<f32>,
};
@group(0) @binding(0) var<uniform> eye: Eye;
// 絵を、画素の間も混ぜて読む（端の外は端の色）。
@group(0) @binding(1) var smooth_sampler: sampler;

// 時の窓の外（窓が在り、[始め, 終わり) の外）か。
fn is_outside(t: f32) -> bool {
    return eye.window.z > 0.5 && (t < eye.window.x || t >= eye.window.y);
}

// 目から見た向き（右・上・手前）を、世界の向きにする。
fn to_world(v: vec3<f32>) -> vec3<f32> {
    return eye.right.xyz * v.x + eye.up.xyz * v.y + eye.back.xyz * v.z;
}

// 四角の角 `v`（0〜3）の、真ん中からの位置（-1〜1）。
fn corner(v: u32) -> vec2<f32> {
    return vec2<f32>(f32(v & 1u) * 2.0 - 1.0, f32(v >> 1u) * 2.0 - 1.0);
}

// 枠の全面を 1 枚で覆う四角。
struct Full {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) v: u32) -> Full {
    let c = corner(v);
    return Full(vec4<f32>(c, 0.0, 1.0), vec2<f32>(0.5 + 0.5 * c.x, 0.5 - 0.5 * c.y));
}

// 止まっている間に重ねる枚ごとの、画素の内のずれ（-0.5〜0.5。動いている間は 0）。
fn jitter() -> vec2<f32> {
    let n = eye.size.w;
    if (n < 0.5) {
        return vec2<f32>(0.0);
    }
    // 黄金比を 2 次元に広げた並び（どこで止めても、画素の内に均しく散る）。
    return fract(n * vec2<f32>(0.7548777, 0.5698403)) - 0.5;
}

// 画面の位置 `clip` を、今の枚のずれの分だけ動かす。
fn jittered(clip: vec4<f32>) -> vec4<f32> {
    return clip - vec4<f32>(jitter() / eye.size.xy * vec2<f32>(2.0, -2.0) * clip.w, 0.0, 0.0);
}

// 画素（枠の左上から）を通る、目からの線の向き。長さは、深さが 1 進む分（深さ t の所は `eye.place.xyz + ray(px) * t`）。
fn ray(px: vec2<f32>) -> vec3<f32> {
    let focal = vec2<f32>(length(eye.matrix[0].xyz), length(eye.matrix[1].xyz));
    let at = ((px + jitter()) / eye.size.xy * 2.0 - 1.0) * vec2<f32>(1.0, -1.0) / focal;
    return to_world(vec3<f32>(at, -1.0));
}

// 線 `d` が床に当たる所の、目からの深さ。当たらなければ負。
fn floor_at(d: vec3<f32>) -> f32 {
    let t = (floor_z() - eye.place.z) / d.z;
    return select(-1.0, t, t > 0.0 && t < 60.0);
}

// 床の高さと、床からの高さ（床から箱の中へ向かう側が正）。
fn floor_z() -> f32 {
    return -eye.room.w * eye.room.z;
}
fn above_floor(z: f32) -> f32 {
    return (z - floor_z()) * eye.room.w;
}

// gamma の値と、光の量（linear）の行き来。
fn linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c < vec3<f32>(0.04045));
}
fn gamma(light: vec3<f32>) -> vec3<f32> {
    let c = max(light, vec3<f32>(0.0));
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c < vec3<f32>(0.0031308));
}
