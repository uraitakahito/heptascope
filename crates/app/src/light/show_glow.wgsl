// 見せる段の、にじみの在る時の物。点の上では弱める（色を読む所を、白くしない）。
@group(1) @binding(1) var bright: texture_2d<f32>;

fn glow(uv: vec2<f32>, solid: f32) -> vec3<f32> {
    return textureSampleLevel(bright, smooth_sampler, uv, 0.0).rgb * 0.6 * mix(1.0, 0.35, solid);
}
