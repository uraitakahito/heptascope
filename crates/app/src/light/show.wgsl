// 見せる段: 光の量の絵を、画面の色にして egui の枠に重ねる（a が 0 の所は、下に描いてある物に足す）。

@group(1) @binding(0) var image: texture_2d<f32>;

// 光の量を、gamma の値にする。1 を越えた分は、色相を保って白へ寄せる。
fn developed(light: vec3<f32>) -> vec3<f32> {
    let peak = max(light.r, max(light.g, light.b));
    if (peak <= 1.0) {
        return gamma(light);
    }
    return gamma(mix(light / peak, vec3<f32>(1.0), 1.0 - exp(-(peak - 1.0) * 0.45)));
}

fn tap(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(image, smooth_sampler, uv, 0.0);
}

fn brightness(uv: vec2<f32>) -> f32 {
    return dot(developed(tap(uv).rgb), vec3<f32>(0.2126, 0.7152, 0.0722));
}

// 縁（まわりの 4 画素と明るさが違う所）だけを、縁に沿って均す。
fn eased(uv: vec2<f32>) -> vec4<f32> {
    let px = 1.0 / eye.size.xy;
    let here = brightness(uv);
    let left = brightness(uv - vec2<f32>(px.x, 0.0));
    let right = brightness(uv + vec2<f32>(px.x, 0.0));
    let up = brightness(uv - vec2<f32>(0.0, px.y));
    let down = brightness(uv + vec2<f32>(0.0, px.y));
    let hi = max(here, max(max(left, right), max(up, down)));
    let lo = min(here, min(min(left, right), min(up, down)));
    let middle = tap(uv);
    if (hi - lo < 0.06) {
        return middle;
    }
    let along = vec2<f32>(down - up, left - right);
    let step = along / max(length(along), 0.001) * px * 0.75;
    return middle * 0.34 + (tap(uv + step) + tap(uv - step)) * 0.33;
}

// 見せる色（gamma の値）。暗い床の坂に段が見えないように、1 段に満たない幅で散らす。
fn shown(i: Full) -> vec4<f32> {
    // 重ねている間は、縁がもう滑らか。動いている間だけ均す。
    var c = tap(i.uv);
    if (eye.size.w < 0.5) {
        c = eased(i.uv);
    }
    let solid = clamp(c.a, 0.0, 1.0);
    let light = c.rgb + glow(i.uv, solid);
    let noise = fract(52.9829189 * fract(dot(floor(i.pos.xy), vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
    return vec4<f32>(developed(light) + noise / 255.0, solid);
}

// 描く先が gamma の形（eframe が選ぶ Rgba8Unorm・Bgra8Unorm）の時。
@fragment
fn fs_show(i: Full) -> @location(0) vec4<f32> {
    return shown(i);
}

// 描く先が sRGB の形の時（GPU が gamma に戻す）。
@fragment
fn fs_show_linear(i: Full) -> @location(0) vec4<f32> {
    let c = shown(i);
    return vec4<f32>(linear(c.rgb), c.a);
}
