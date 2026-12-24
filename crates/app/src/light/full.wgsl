// 光の段（きれいな描き方）: 半分の細かさの影・陰・映り込みを元の細かさへ戻し、材質ごとに光を足す。

@group(1) @binding(0) var colors: texture_2d<f32>;
@group(1) @binding(1) var normals: texture_2d<f32>;
@group(1) @binding(2) var distances: texture_2d<f32>;
@group(1) @binding(3) var soft: texture_2d<f32>;
@group(1) @binding(4) var reflected: texture_2d<f32>;
@group(1) @binding(5) var heights: texture_2d<f32>;

// 真上の灯りの、くっきりした影（足元の縁を決める）。高さの絵の 4 画素を混ぜて、縁の段を消す。
fn sharp_light(p: vec3<f32>, slack: f32) -> f32 {
    let size = vec2<f32>(textureDimensions(heights));
    let at = top_uv(p.xy) * size - 0.5;
    let low = floor(at);
    let f = at - low;
    var lit = 0.0;
    for (var y = 0; y < 2; y++) {
        for (var x = 0; x < 2; x++) {
            let e = vec2<f32>(f32(x), f32(y));
            let w = mix(1.0 - f, f, e);
            let height = textureLoad(heights, vec2<i32>(clamp(low + e, vec2<f32>(0.0), size - 1.0)), 0).x;
            lit += w.x * w.y * step(height, above_floor(p.z) + slack);
        }
    }
    return lit;
}

// つやの芯: 目の左上の、小さく強い灯り。丸い玉だけに映す（平らな面では、面いっぱいに光ってしまう）。
fn glint(d: vec3<f32>) -> f32 {
    let e = vec3<f32>(dot(d, eye.right.xyz), dot(d, eye.up.xyz), dot(d, eye.back.xyz));
    return fall(0.085, 0.045, length(e.xy - vec2<f32>(-0.56, 0.62))) * step(0.0, e.z) * 70.0;
}

struct Around {
    soft: vec4<f32>,
    reflected: vec4<f32>,
};

// 半分の細かさの絵を、まわりの 4 画素のうち同じ面の物から混ぜて戻す。
fn around(px: vec2<f32>, distance: f32, n: vec3<f32>) -> Around {
    let last = vec2<i32>(textureDimensions(soft)) - 1;
    let at = px * 0.5 - 0.5;
    let low = floor(at);
    let f = at - low;
    var weight = 0.0;
    var a = vec4<f32>(0.0);
    var b = vec4<f32>(0.0);
    for (var y = 0; y < 2; y++) {
        for (var x = 0; x < 2; x++) {
            let e = vec2<f32>(f32(x), f32(y));
            let q = clamp(vec2<i32>(low + e), vec2<i32>(0), last);
            let w = mix(1.0 - f, f, e);
            // 同じ面が 1 つも無い所（細い物）でも、割り算ができるように少し入れる。
            let k = w.x * w.y * (0.002 + alike(distance, n, full_pixel(vec2<f32>(q))));
            a += textureLoad(soft, q, 0) * k;
            b += textureLoad(reflected, q, 0) * k;
            weight += k;
        }
    }
    return Around(a / weight, b / weight);
}

@fragment
fn fs_full(i: Full) -> @location(0) vec4<f32> {
    let px = i.pos.xy;
    let at = vec2<i32>(px);
    let d = ray(px);
    let v = -normalize(d);
    let distance = textureLoad(distances, at, 0).x;
    let normal = textureLoad(normals, at, 0);
    let near = around(px, distance, normal.xyz);
    let open = near.soft.y;
    if (distance > 0.0) {
        let p = eye.place.xyz + d * distance;
        let n = normalize(normal.xyz);
        let r = reflect(-v, n);
        let share = mirror_share(n, v);
        let lit = mix(near.soft.x, sharp_light(p + n * 0.006, 0.014), 0.45);
        let color = linear(textureLoad(colors, at, 0).rgb) * diffuse(n, lit, open) * (1.0 - share);
        // 囲まれた所には、灯りも映りにくい。
        let shine = lamps(r, 0.12) * mix(0.35, 1.0, open) + glint(r) * normal.w;
        return vec4<f32>(color + shine * share, 1.0);
    }
    // 床は、下に描いてある箱の線と帯に、光を足す（a は 0）。
    let t = floor_at(d);
    if (t < 0.0) {
        return vec4<f32>(0.0);
    }
    let p = eye.place.xyz + d * t;
    let sharp = sharp_light(p, 0.004);
    let share = 0.05 + 0.95 * pow(1.0 - abs(v.z), 5.0);
    // 床は、点より目立たないように暗い。影の中は真っ黒にする（床を暗くした分、影の縁が見えにくくなるのを補う）。
    let plain = FLOOR * 0.44 * mix(near.soft.x, sharp, 0.75);
    // 映り込みは、影の中では弱める（影の形を先に見せる）。
    let mirrored = near.reflected.rgb * 9.1 * mix(0.05, 1.0, sharp);
    let sky = lamps(reflect(-v, vec3<f32>(0.0, 0.0, eye.room.w)), 0.5) * 0.05 * (1.0 - near.reflected.a);
    return vec4<f32>((plain + (mirrored + sky) * share) * floor_fade(p, px), 0.0);
}
