// ガラスの段: 時の窓の外の点を、色の無いガラスで描く（縁に映る灯りだけが見え、後ろの点が透ける）。
// 重なった所は、足さずに、いちばん明るい物を残す（light.rs の `Onto::Brightest`。足すと、点の多い期間で真っ白に飛ぶ）。

@vertex
fn vs_glass(
    @builtin(vertex_index) v: u32,
    @location(0) center: vec3<f32>,
    @location(1) radius: f32,
    @location(2) color: vec4<f32>,
    @location(3) t: f32,
) -> Point {
    if (!is_outside(t)) {
        return no_point();
    }
    return quad(v, center, radius, color);
}

struct Glass {
    @location(0) light: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_glass(i: Point) -> Glass {
    let s = surface(i32(i.color.a), i.at);
    if (!s.hit) {
        discard;
    }
    let p = i.center.xyz + to_world(vec3<f32>(i.at, s.height)) * i.center.w;
    let clip = vec4<f32>(p, 1.0) * eye.matrix;
    let n = to_world(s.normal);
    let v = normalize(eye.place.xyz - p);
    let share = 0.04 + 0.96 * pow(1.0 - max(dot(n, v), 0.0), 3.0);
    let light = lamps(reflect(-v, n), 0.05) * share * 0.8 + vec3<f32>(0.5, 0.65, 0.8) * share * share * 0.16;
    return Glass(vec4<f32>(light, 0.0), clamp(clip.z / clip.w, 0.0, 1.0));
}
