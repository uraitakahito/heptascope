// 床に映る側: 点を、床を境に裏返した所に、半分の細かさで描く（光を当てた色と、目からの深さ）。床の光の段が、これを床に映す。

@vertex
fn vs_mirror(
    @builtin(vertex_index) v: u32,
    @location(0) center: vec3<f32>,
    @location(1) radius: f32,
    @location(2) color: vec4<f32>,
    @location(3) t: f32,
) -> Point {
    if (is_outside(t)) {
        return no_point();
    }
    return quad(v, vec3<f32>(center.xy, 2.0 * floor_z() - center.z), radius, color);
}

struct Mirrored {
    // 光の量と、目からの深さ（点が無ければ 0）。
    @location(0) light: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_mirror(i: Point) -> Mirrored {
    let s = surface(i32(i.color.a), i.at);
    if (!s.hit) {
        discard;
    }
    let p = i.center.xyz + to_world(vec3<f32>(i.at, s.height)) * i.center.w;
    let clip = vec4<f32>(p, 1.0) * eye.matrix;
    // 光は、裏返す前の向きで当てる。
    let back = vec3<f32>(1.0, 1.0, -1.0);
    let n = to_world(s.normal) * back;
    let v = normalize(eye.place.xyz - p) * back;
    let share = mirror_share(n, v);
    let light = linear(i.color.rgb) * diffuse(n, 1.0, 1.0) * (1.0 - share) + lamps(reflect(-v, n), 0.2) * share;
    return Mirrored(vec4<f32>(light, clip.w), clamp(clip.z / clip.w, 0.0, 1.0));
}
