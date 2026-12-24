// 真上から見た高さの絵: 時の窓の内の点の、床からの高さ（いちばん高い所。点が無ければ 0）。灯りが真上に在るので、これより低い所が影。
// 目を動かしても替わらない（形は目に向けて回るので、影はどの形も玉の影にする）。

@vertex
fn vs_top(
    @builtin(vertex_index) v: u32,
    @location(0) center: vec3<f32>,
    @location(1) radius: f32,
    @location(3) t: f32,
) -> Point {
    if (is_outside(t)) {
        return no_point();
    }
    let at = corner(v);
    let r = radius * eye.right.w;
    let uv = top_uv(center.xy + at * r);
    return Point(vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.5, 1.0), at, vec4<f32>(center, r), vec4<f32>(0.0));
}

struct Height {
    @location(0) height: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_top(i: Point) -> Height {
    let k = 1.0 - dot(i.at, i.at);
    if (k < 0.0) {
        discard;
    }
    let height = max(above_floor(i.center.z) + sqrt(k) * i.center.w, 0.0);
    // 高い所ほど手前。
    return Height(vec4<f32>(height, 0.0, 0.0, 1.0), clamp(1.0 - height * 0.25, 0.0, 1.0));
}
