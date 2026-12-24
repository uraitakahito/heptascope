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
    // 描く枠の幅と高さ（画素）・使わない・使わない。
    size: vec4<f32>,
    // 時の窓の始めと終わり（期間の初めからの秒）・窓が在れば 1・使わない。
    window: vec4<f32>,
};
@group(0) @binding(0) var<uniform> eye: Eye;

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
