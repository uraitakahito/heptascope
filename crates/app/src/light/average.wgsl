// 重ねる段: 止まっている間、画素の内で少しずつずらして描いた枚を、同じ重みで混ぜる（混ぜる割合は、描く側が枚ごとに決める）。
// 縁が滑らかになり、影のざらつきが消える。

@group(1) @binding(0) var image: texture_2d<f32>;

@fragment
fn fs_average(i: Full) -> @location(0) vec4<f32> {
    return textureLoad(image, vec2<i32>(i.pos.xy), 0);
}
