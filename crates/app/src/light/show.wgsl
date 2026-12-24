// 見せる段: 出来た絵を、egui の枠に重ねる。

@group(1) @binding(0) var image: texture_2d<f32>;

fn shown(uv: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(image));
    return textureLoad(image, vec2<i32>(clamp(uv * size, vec2<f32>(0.0), size - 1.0)), 0);
}

fn linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c < vec3<f32>(0.04045));
}

// 描く先が gamma の形（eframe が選ぶ Rgba8Unorm・Bgra8Unorm）の時。
@fragment
fn fs_show(i: Full) -> @location(0) vec4<f32> {
    return shown(i.uv);
}

// 描く先が sRGB の形の時（GPU が gamma に戻す）。
@fragment
fn fs_show_linear(i: Full) -> @location(0) vec4<f32> {
    let c = shown(i.uv);
    return vec4<f32>(linear(c.rgb), c.a);
}
