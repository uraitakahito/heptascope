// 半分の細かさの絵を作る段と読む段が、どちらも使う物。

// 半分の絵の画素 `at` が受け持つ、元の絵の画素。重ねる枚ごとに 4 つを順に回る。
fn full_pixel(at: vec2<f32>) -> vec2<i32> {
    let k = i32(eye.size.w) & 3;
    return min(vec2<i32>(at) * 2 + vec2<i32>(k & 1, (k >> 1) ^ (k & 1)), vec2<i32>(eye.size.xy) - 1);
}

// 目からの深さ `distance`・向き `n` の面と、画素 `at` の面が、同じ面とみなせる割合（床どうしは、いつも同じ）。
fn alike(distance: f32, n: vec3<f32>, at: vec2<i32>) -> f32 {
    let other = textureLoad(distances, at, 0).x;
    if ((distance > 0.0) != (other > 0.0)) {
        return 0.0;
    }
    if (distance <= 0.0) {
        return 1.0;
    }
    return step(abs(distance - other), 0.02 * distance) * smoothstep(0.55, 0.95, dot(n, textureLoad(normals, at, 0).xyz));
}
