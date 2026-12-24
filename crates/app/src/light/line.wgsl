// 落とし線: 時の窓の内の点から、真下の床まで。床の同じ所に点が集まるほど薄くし、床へ向けて濃くする。

struct Line {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) light: vec4<f32>,
    // 点で 0、床で 1。
    @location(1) along: f32,
};

@vertex
fn vs_line(
    @builtin(vertex_index) v: u32,
    @location(0) center: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) t: f32,
    @location(4) crowd: f32,
) -> Line {
    let top = vec4<f32>(center, 1.0) * eye.matrix;
    let foot = vec4<f32>(center.xy, floor_z(), 1.0) * eye.matrix;
    if (is_outside(t) || min(top.w, foot.w) < eye.place.w) {
        return Line(vec4<f32>(2.0, 2.0, 2.0, 1.0), vec4<f32>(0.0), 0.0);
    }
    // 太さは、どこでも画面の 1 点。
    let along = (foot.xy / foot.w - top.xy / top.w) * eye.size.xy;
    let across = vec2<f32>(-along.y, along.x) / max(length(along), 1e-6);
    let end = select(top, foot, (v >> 1u) == 1u);
    let off = across * (f32(v & 1u) * 2.0 - 1.0) * eye.size.z / eye.size.xy * end.w;
    // `crowd` は、床の同じ升に在る点の数。
    let thin = min(2.0 / max(crowd, 1.0), 1.0);
    return Line(jittered(vec4<f32>(end.xy + off, end.zw)), vec4<f32>(linear(color.rgb) * 0.17 * thin * thin, 0.0), f32(v >> 1u));
}

@fragment
fn fs_line(i: Line) -> @location(0) vec4<f32> {
    return i.light * mix(0.12, 1.0, i.along * i.along);
}
