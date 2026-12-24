// 影・陰・床の映り込みの段。半分の細かさで計算し、ざらつきは、次のぼかしの段（blur.wgsl）と、止まっている間の重ねで消す。

@group(1) @binding(0) var normals: texture_2d<f32>;
@group(1) @binding(1) var distances: texture_2d<f32>;
@group(1) @binding(2) var mirrored: texture_2d<f32>;
@group(1) @binding(3) var heights: texture_2d<f32>;

// 真上の灯りの半径（箱の幅は 2）。大きいほど影がぼける。
const LAMP = 0.30;
// 陰（近くの物に囲まれて暗くなる所）を探す半径。
const NEARBY = 0.10;

// 画素ごとに決まった 0〜1 の数。4×4 の升の中で重ならず（ぼかしの段でざらつきが消える）、重ねる枚ごとに替わる。
fn noise(at: vec2<f32>, k: f32) -> f32 {
    var order = array<f32, 16>(0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
    let q = vec2<u32>(at) & vec2<u32>(3u);
    return fract((order[q.y * 4u + q.x] + 0.5) / 16.0 + k * 0.7548777 + eye.size.w * 0.6180339);
}

// 半径 1 の円の中の、`n` 個のうち `i` 番目の所（均しく散らし、`turn` だけ回す）。
fn disc(i: f32, n: f32, turn: f32) -> vec2<f32> {
    let angle = i * 2.3999632 + turn * 6.2831853;
    return vec2<f32>(cos(angle), sin(angle)) * sqrt((i + 0.5) / n);
}

fn height_at(xy: vec2<f32>) -> f32 {
    let size = vec2<f32>(textureDimensions(heights));
    return textureLoad(heights, vec2<i32>(clamp(top_uv(xy) * size, vec2<f32>(0.0), size - 1.0)), 0).x;
}

// 広い灯りの柔らかい影（1 で、みな当たる）: まわりの遮る物の高さの平均から、ぼける幅を決める。遠い物の影ほどぼける。
fn soft_light(p: vec3<f32>, slack: f32, turn: f32) -> f32 {
    let here = above_floor(p.z);
    let reach = LAMP * max(2.0 * eye.room.z - here, 0.02);
    var sum = 0.0;
    var blockers = 0.0;
    for (var i = 0.0; i < 8.0; i += 1.0) {
        let height = height_at(p.xy + disc(i, 8.0, turn) * reach);
        if (height > here + slack) {
            sum += height;
            blockers += 1.0;
        }
    }
    if (blockers < 0.5) {
        return 1.0;
    }
    let blur = max(LAMP * (sum / blockers - here), 0.002);
    var lit = 0.0;
    for (var i = 0.0; i < 10.0; i += 1.0) {
        lit += step(height_at(p.xy + disc(i, 10.0, turn + 0.37) * blur), here + slack);
    }
    return lit / 10.0;
}

// まわりの開け具合（1 で、囲む物が無い）: 面の外側の近くの 8 か所が、見えている物の後ろに隠れているかを数える。
fn openness(p: vec3<f32>, n: vec3<f32>, radius: f32, at: vec2<f32>) -> f32 {
    var hidden = 0.0;
    for (var i = 0.0; i < 8.0; i += 1.0) {
        let angle = (noise(at, 1.0) + i * 0.6180339) * 6.2831853;
        let z = 1.0 - 2.0 * fract(noise(at, 2.0) + (i + 0.5) / 8.0);
        let s = sqrt(max(1.0 - z * z, 0.0));
        let far = 0.08 + 0.92 * fract(noise(at, 3.0) + i * 0.7548777);
        let q = p + normalize(vec3<f32>(cos(angle) * s, sin(angle) * s, z) + n * 1.02) * radius * far;
        let clip = vec4<f32>(q, 1.0) * eye.matrix;
        let uv = clip.xy / clip.w * vec2<f32>(0.5, -0.5) + 0.5;
        if (any(uv < vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0))) {
            continue;
        }
        let seen = textureLoad(distances, vec2<i32>(uv * eye.size.xy), 0).x;
        if (seen > 0.0 && seen < clip.w - 0.004) {
            hidden += fall(radius * 3.0, radius * 0.5, clip.w - seen);
        }
    }
    return 1.0 - hidden / 8.0;
}

// 床の、目からの深さ `t` の所に映る物（光の量と、映る割合）。床から離れた物ほど薄く映る。
fn reflection(at: vec2<f32>, t: f32) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(mirrored));
    let gap = clamp((textureLoad(mirrored, vec2<i32>(at), 0).w - t) * 2.0, 0.05, 1.0);
    var sum = vec4<f32>(0.0);
    for (var i = 0.0; i < 4.0; i += 1.0) {
        // 床のざらつきの分だけ、縦に長くぼかす。
        let off = disc(i, 4.0, noise(at, 6.0)) * vec2<f32>(0.24, 0.72) * eye.size.z * gap;
        let m = textureLoad(mirrored, vec2<i32>(clamp(at + off, vec2<f32>(0.0), size - 1.0)), 0);
        if (m.w > 0.0) {
            sum += vec4<f32>(m.rgb * (1.0 - 0.65 * clamp((m.w - t) * 0.9, 0.0, 1.0)), 1.0) * 0.25;
        }
    }
    return sum;
}

struct Shade {
    // 真上の灯りが当たる割合と、まわりの開け具合。
    @location(0) soft: vec4<f32>,
    // 床に映る光の量と、映る割合。
    @location(1) reflected: vec4<f32>,
};

@fragment
fn fs_shade(i: Full) -> Shade {
    let at = i.pos.xy;
    let pixel = full_pixel(at);
    let d = ray(vec2<f32>(pixel) + 0.5);
    let distance = textureLoad(distances, pixel, 0).x;
    if (distance > 0.0) {
        let p = eye.place.xyz + d * distance;
        let n = normalize(textureLoad(normals, pixel, 0).xyz);
        let lit = soft_light(p + n * 0.006, 0.014, noise(at, 4.0));
        return Shade(vec4<f32>(lit, openness(p, n, NEARBY, at), 0.0, 1.0), vec4<f32>(0.0));
    }
    let t = floor_at(d);
    if (t < 0.0) {
        return Shade(vec4<f32>(1.0), vec4<f32>(0.0));
    }
    let p = eye.place.xyz + d * t;
    let open = openness(p, vec3<f32>(0.0, 0.0, eye.room.w), NEARBY * 2.2, at);
    return Shade(vec4<f32>(soft_light(p, 0.004, noise(at, 4.0)), open, 0.0, 1.0), reflection(at, t));
}
