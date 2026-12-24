// 点 1 つを、目に向けた四角 1 枚で描く。面は、画素ごとに計算する（網目を持たない）。
//
// 形は、どこへ回しても同じ向きを目に見せる（段の見分けが、回しても変わらない。凡例の絵と同じ向き）。
// PLANES・FIRST・REACH・RING・BALL は、form.rs の立体から light.rs が書き出して、この前に足す。

struct Point {
    @builtin(position) pos: vec4<f32>,
    // 点の中心からの位置（目の右・上。点の半径が 1）。
    @location(0) at: vec2<f32>,
    // 点の中心（世界）と半径（世界の長さ）。
    @location(1) @interpolate(flat) center: vec4<f32>,
    // 点の色（gamma の値）と、形の番号。
    @location(2) @interpolate(flat) color: vec4<f32>,
};

// 描かない点（枠の外へ出す）。
fn no_point() -> Point {
    return Point(vec4<f32>(2.0, 2.0, 2.0, 1.0), vec2<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
}

// 四角の角 `v`。大きさは、芯の Eye::apparent と同じ遠近（半径 × 目の距離 / 深さ）になる。
fn quad(v: u32, center: vec3<f32>, radius: f32, color: vec4<f32>) -> Point {
    // 中心が手前の限りより近い点は、CPU の写しと同じく描かない。
    if ((vec4<f32>(center, 1.0) * eye.matrix).w < eye.place.w) {
        return no_point();
    }
    let form = i32(round(color.a * 255.0));
    let at = corner(v) * REACH[clamp(form, 0, BALL)];
    let r = radius * eye.right.w;
    let pos = vec4<f32>(center + to_world(vec3<f32>(at, 0.0)) * r, 1.0) * eye.matrix;
    return Point(jittered(pos), at, vec4<f32>(center, r), vec4<f32>(color.rgb, f32(form)));
}

struct Surface {
    // 面が在るか。
    hit: bool,
    // 点の中心から目の側への高さ（点の半径が 1）と、面の法線（目の右・上・手前）。
    height: f32,
    normal: vec3<f32>,
};

const NOTHING = Surface(false, 0.0, vec3<f32>(0.0, 0.0, 1.0));

// 形 `form` の、中心から `at` の所の、目の側の面。
fn surface(form: i32, at: vec2<f32>) -> Surface {
    if (form == BALL) {
        let k = 1.0 - dot(at, at);
        if (k <= 0.0) {
            return NOTHING;
        }
        let z = sqrt(k);
        return Surface(true, z, vec3<f32>(at, z));
    }
    if (form == RING) {
        // 輪は、太さの在る管（真ん中の半径 RING_MIDDLE・管の半径 RING_HALF）。
        let r = length(at);
        let off = r - RING_MIDDLE;
        let k = RING_HALF * RING_HALF - off * off;
        if (k <= 0.0) {
            return NOTHING;
        }
        let z = sqrt(k);
        return Surface(true, z, vec3<f32>(at / r * off, z) / RING_HALF);
    }
    // 立体はへこみが無いので、目の側を向く面のうちいちばん低い所が表、向こうを向く面のうちいちばん高い所が裏。
    var planes = PLANES;
    var bounds = FIRST;
    let first = bounds[form];
    let last = bounds[form + 1];
    var front = 100.0;
    var rear = -100.0;
    for (var i = first; i < last; i++) {
        let plane = planes[i];
        let rest = plane.w - dot(plane.xy, at);
        if (plane.z > 1e-4) {
            front = min(front, rest / plane.z);
        } else if (plane.z < -1e-4) {
            rear = max(rear, rest / plane.z);
        } else if (rest < 0.0) {
            return NOTHING;
        }
    }
    if (front < rear) {
        return NOTHING;
    }
    // 角と縁は、近い面の法線を混ぜて少し丸める（縁に細い光が乗り、面の境が見える）。
    var normal = vec3<f32>(0.0);
    for (var i = first; i < last; i++) {
        let plane = planes[i];
        let off = plane.w - dot(plane.xyz, vec3<f32>(at, front));
        normal += plane.xyz * exp(-max(off, 0.0) * 26.0);
    }
    return Surface(true, front, normalize(normal));
}
