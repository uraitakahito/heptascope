// ぼかしの段: 影・陰・映り込みのざらつきを、4×4 の升で均す。面の違う画素は混ぜない（玉の縁から、影がにじまない）。

@group(1) @binding(0) var normals: texture_2d<f32>;
@group(1) @binding(1) var distances: texture_2d<f32>;
@group(1) @binding(2) var soft: texture_2d<f32>;
@group(1) @binding(3) var reflected: texture_2d<f32>;

struct Blurred {
    @location(0) soft: vec4<f32>,
    @location(1) reflected: vec4<f32>,
};

@fragment
fn fs_blur(i: Full) -> Blurred {
    let at = vec2<i32>(i.pos.xy);
    let last = vec2<i32>(textureDimensions(soft)) - 1;
    let pixel = full_pixel(i.pos.xy);
    let distance = textureLoad(distances, pixel, 0).x;
    let n = textureLoad(normals, pixel, 0).xyz;
    // 自分は、いつも少し入れる（まわりに同じ面が無くても、割り算ができる）。
    var weight = 0.001;
    var a = textureLoad(soft, at, 0) * weight;
    var b = textureLoad(reflected, at, 0) * weight;
    for (var y = -2; y < 2; y++) {
        for (var x = -2; x < 2; x++) {
            let q = clamp(at + vec2<i32>(x, y), vec2<i32>(0), last);
            let k = alike(distance, n, full_pixel(vec2<f32>(q)));
            a += textureLoad(soft, q, 0) * k;
            b += textureLoad(reflected, q, 0) * k;
            weight += k;
        }
    }
    return Blurred(a / weight, b / weight);
}
