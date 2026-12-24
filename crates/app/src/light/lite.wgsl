// 光の段（軽い描き方）: 影は 1 か所だけを引き、陰と映り込みは計算しない。

@group(1) @binding(0) var colors: texture_2d<f32>;
@group(1) @binding(1) var normals: texture_2d<f32>;
@group(1) @binding(2) var distances: texture_2d<f32>;
@group(1) @binding(3) var heights: texture_2d<f32>;

// 位置 `p` に、真上の灯りが当たるか。`slack` より低い差は、自分の影とみなして数えない。
fn is_lit(p: vec3<f32>, slack: f32) -> f32 {
    let size = vec2<f32>(textureDimensions(heights));
    let at = vec2<i32>(clamp(top_uv(p.xy) * size, vec2<f32>(0.0), size - 1.0));
    return step(textureLoad(heights, at, 0).x, above_floor(p.z) + slack);
}

@fragment
fn fs_lite(i: Full) -> @location(0) vec4<f32> {
    let at = vec2<i32>(i.pos.xy);
    let d = ray(i.pos.xy);
    let v = -normalize(d);
    let distance = textureLoad(distances, at, 0).x;
    if (distance > 0.0) {
        let p = eye.place.xyz + d * distance;
        let n = normalize(textureLoad(normals, at, 0).xyz);
        let share = mirror_share(n, v);
        let color = linear(textureLoad(colors, at, 0).rgb) * diffuse(n, is_lit(p, 0.02), 0.85);
        return vec4<f32>(color * (1.0 - share) + lamps(reflect(-v, n), 0.12) * share, 1.0);
    }
    // 床は、下に描いてある箱の線と帯に、光を足す（a は 0）。
    let t = floor_at(d);
    if (t < 0.0) {
        return vec4<f32>(0.0);
    }
    let p = eye.place.xyz + d * t;
    return vec4<f32>(FLOOR * (0.35 + 0.65 * is_lit(p, 0.004)) * floor_fade(p, i.pos.xy), 0.0);
}
