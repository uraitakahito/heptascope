// にじみ: 1 を越えて明るい所だけを取り出し、半分ずつ縮めてから、広げながら足し戻す。
// 縮め方と広げ方は、ゲームなどで広く使われる公開の方法（J. Jimenez, SIGGRAPH 2014 の講演）。

@group(1) @binding(0) var image: texture_2d<f32>;

fn tap(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(image, smooth_sampler, uv, 0.0);
}

// 13 か所を混ぜて、半分に縮める（小さく明るい点が、ちらつかない）。
fn shrunk(uv: vec2<f32>) -> vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(image));
    var c = tap(uv) * 0.125;
    c += (tap(uv + px * vec2<f32>(-1.0, -1.0)) + tap(uv + px * vec2<f32>(1.0, -1.0))
        + tap(uv + px * vec2<f32>(-1.0, 1.0)) + tap(uv + px)) * 0.125;
    c += (tap(uv + px * vec2<f32>(-2.0, 0.0)) + tap(uv + px * vec2<f32>(2.0, 0.0))
        + tap(uv + px * vec2<f32>(0.0, -2.0)) + tap(uv + px * vec2<f32>(0.0, 2.0))) * 0.0625;
    c += (tap(uv + px * vec2<f32>(-2.0, -2.0)) + tap(uv + px * vec2<f32>(2.0, -2.0))
        + tap(uv + px * vec2<f32>(-2.0, 2.0)) + tap(uv + px * 2.0)) * 0.03125;
    return c;
}

@fragment
fn fs_bright(i: Full) -> @location(0) vec4<f32> {
    let c = shrunk(i.uv).rgb;
    let peak = max(c.r, max(c.g, c.b));
    return vec4<f32>(c * max(peak - 1.0, 0.0) / max(peak, 0.001), 0.0);
}

@fragment
fn fs_shrink(i: Full) -> @location(0) vec4<f32> {
    return shrunk(i.uv);
}

// まわりの 9 か所を混ぜて倍に広げる（書く先の、同じ大きさの絵に足す）。
@fragment
fn fs_widen(i: Full) -> @location(0) vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(image));
    var c = tap(i.uv) * 4.0;
    c += (tap(i.uv + px * vec2<f32>(-1.0, 0.0)) + tap(i.uv + px * vec2<f32>(1.0, 0.0))
        + tap(i.uv + px * vec2<f32>(0.0, -1.0)) + tap(i.uv + px * vec2<f32>(0.0, 1.0))) * 2.0;
    c += tap(i.uv - px) + tap(i.uv + px) + tap(i.uv + px * vec2<f32>(1.0, -1.0)) + tap(i.uv + px * vec2<f32>(-1.0, 1.0));
    return c / 16.0 * 0.8;
}
