// Light behind and around the window's shapes. Colors are gamma encoded, like
// the rest of the frame. Positions are physical pixels.
struct Light {
    area: vec4f,     // left, top, width, height
    clock: vec4f,    // seconds, energy, corner radius, kind
    pointer: vec4f,  // x, y, pixels per point, pointer strength
    focus: vec4f,    // x, y, halo radius, ripple age
    base: vec4f,     // color, opacity
    first: vec4f,
    second: vec4f,
    third: vec4f,
}

@group(0) @binding(0) var<uniform> u: Light;

@vertex
fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(p * 2.0 - 1.0, 0.0, 1.0);
}

fn hash(p: vec2f) -> f32 {
    var q = fract(vec3f(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2f(1.0, 0.0)), s.x),
        mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), s.x),
        s.y,
    );
}

// Each layer has its own angle, so the lattices do not add up to an edge.
fn cloud(p: vec2f) -> f32 {
    let a = mat2x2f(0.80, 0.60, -0.60, 0.80) * p;
    let b = mat2x2f(0.28, 0.96, -0.96, 0.28) * p;
    let c = mat2x2f(0.96, -0.28, 0.28, 0.96) * p;
    return noise(a) * 0.50 + noise(b * 1.9 + 11.7) * 0.32 + noise(c * 3.7 + 5.1) * 0.18;
}

fn backdrop(px: vec2f) -> vec4f {
    let time = u.clock.x;
    let energy = u.clock.y;
    let scale = u.pointer.z;
    let uv = px / u.area.zw;

    // The light stays near the top edge and the lower corners. Text keeps a
    // calm surface.
    let top = exp(-uv.y * 4.2);
    let corner = exp(-length((uv - vec2f(1.0, 1.05)) * vec2f(1.6, 2.6)) * 1.9);
    var color = u.base.rgb;
    // The veil and drift only show where either factor is visible; in the
    // calm center the four cloud() calls disappear entirely.
    if top >= 0.005 || corner >= 0.005 {
        let p = px / (560.0 * scale);
        let warp = vec2f(cloud(p + time * 0.035), cloud(p + vec2f(7.3, 2.1) - time * 0.028));
        let field = cloud(p * 0.8 + warp * 1.5 + vec2f(time * 0.02, 0.0));
        let veil = smoothstep(0.24, 0.88, field);
        let drift = smoothstep(0.28, 0.92, cloud(p * 0.7 - warp + 3.7));
        color = mix(color, u.first.rgb, veil * top * (0.13 + 0.15 * energy));
        color = mix(color, u.second.rgb, drift * (top * 0.10 + corner * 0.10) * (1.0 + energy));
    }

    // A halo behind the mark on the welcome page.
    let away = distance(px, u.focus.xy);
    let halo = exp(-pow(away / max(u.focus.z, 1.0), 2.0)) * step(1.0, u.focus.z);
    if halo >= 0.005 {
        let rays = 0.72 + 0.28 * cloud(vec2f(atan2(px.y - u.focus.y, px.x - u.focus.x) * 1.4, time * 0.22));
        color = mix(color, u.first.rgb, halo * rays * 0.17);
    }

    // A lattice of points that answers the pointer.
    let cell = 28.0 * scale;
    let local = (fract(px / cell) - 0.5) * cell;
    let point = 1.0 - smoothstep(0.45 * scale, 1.15 * scale, length(local));
    let near = exp(-pow(distance(px, u.pointer.xy) / (170.0 * scale), 2.0)) * u.pointer.w;
    color = mix(color, u.first.rgb, point * (0.05 + 0.10 * halo + 0.38 * near));

    // One ring leaves the editor when a prompt is sent.
    let age = u.focus.w;
    if age < 1.4 {
        let source = vec2f(u.area.z * 0.5, u.area.w);
        let reach = age * 1150.0 * scale;
        let ring = exp(-pow((distance(px, source) - reach) / (70.0 * scale), 2.0));
        let fade = pow(1.0 - age / 1.4, 2.0);
        color = mix(color, u.first.rgb, ring * fade * (0.12 + 0.5 * point));
    }

    let grain = (hash(px + fract(time) * 61.0) - 0.5) / 255.0;
    return vec4f(color + grain, 1.0);
}

fn edge(p: vec2f, half: vec2f, radius: f32) -> f32 {
    let q = abs(p) - half + radius;
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

// Distance along the outline from the top left corner, from 0 to 1.
fn along(p: vec2f, half: vec2f) -> f32 {
    let total = 4.0 * (half.x + half.y);
    if half.y - abs(p.y) < half.x - abs(p.x) {
        if p.y < 0.0 {
            return (p.x + half.x) / total;
        }
        return (2.0 * half.x + 2.0 * half.y + half.x - p.x) / total;
    }
    if p.x > 0.0 {
        return (2.0 * half.x + p.y + half.y) / total;
    }
    return (4.0 * half.x + 2.0 * half.y + half.y - p.y) / total;
}

// Long behind the light, short and soft in front of it.
fn trail(x: f32) -> f32 {
    return pow(x / 0.95, 7.0) * (1.0 - smoothstep(0.93, 1.0, x));
}

fn beam(px: vec2f) -> vec4f {
    let scale = u.pointer.z;
    let half = u.area.zw * 0.5;
    let p = px - u.area.xy - half;
    let d = edge(p, half, u.clock.z);
    let energy = u.clock.y;
    let at = along(p, half);
    let speed = u.clock.x * 0.22;
    let one = trail(fract(at - speed));
    let two = trail(fract(at - speed + 0.5));
    let power = (one + two) * energy;
    let line = 1.0 - smoothstep(0.35 * scale, 1.35 * scale, abs(d + 0.7 * scale));
    let outside = smoothstep(-1.0 * scale, 0.5 * scale, d);
    let glow = exp(-max(d, 0.0) / (9.0 * scale)) * outside;
    let color = mix(u.first.rgb, u.second.rgb, clamp(two * 1.4, 0.0, 1.0));
    let alpha = clamp(line * (0.42 + power) + glow * (0.11 + 0.42 * power), 0.0, 1.0) * u.base.a;
    return vec4f(color * alpha, alpha);
}

fn light(px: vec2f) -> vec4f {
    if u.clock.w < 0.5 {
        return backdrop(px);
    }
    return beam(px);
}

@fragment
fn gamma(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return light(at.xy);
}

@fragment
fn linear(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let c = light(at.xy);
    let rgb = c.rgb;
    let low = rgb / 12.92;
    let high = pow((max(rgb, vec3f(0.0)) + 0.055) / 1.055, vec3f(2.4));
    return vec4f(select(high, low, rgb < vec3f(0.04045)), c.a);
}
