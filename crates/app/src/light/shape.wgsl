// 形の段: 時の窓の内の点の、色・向き・目からの深さを、別々の絵に書く。光は、後の段が、この 3 枚から画素ごとに計算する。

@vertex
fn vs_shape(
    @builtin(vertex_index) v: u32,
    @location(0) center: vec3<f32>,
    @location(1) radius: f32,
    @location(2) color: vec4<f32>,
    @location(3) t: f32,
) -> Point {
    if (is_outside(t)) {
        return no_point();
    }
    return quad(v, center, radius, color);
}

struct Shape {
    // 点の色（gamma の値）。点の在る画素で a が 1。
    @location(0) color: vec4<f32>,
    // 面の向き（世界。長さ 1）と、丸い玉なら 1。
    @location(1) normal: vec4<f32>,
    // 目からの深さ（点が無ければ 0）。
    @location(2) distance: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_shape(i: Point) -> Shape {
    let form = i32(i.color.a);
    let s = surface(form, i.at);
    if (!s.hit) {
        discard;
    }
    let p = i.center.xyz + to_world(vec3<f32>(i.at, s.height)) * i.center.w;
    let clip = vec4<f32>(p, 1.0) * eye.matrix;
    return Shape(
        vec4<f32>(i.color.rgb, 1.0),
        vec4<f32>(to_world(s.normal), select(0.0, 1.0, form == BALL)),
        vec4<f32>(clip.w, 0.0, 0.0, 1.0),
        clamp(clip.z / clip.w, 0.0, 1.0),
    );
}
