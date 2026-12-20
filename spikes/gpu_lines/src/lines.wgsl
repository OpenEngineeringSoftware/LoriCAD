// Each segment is one instance, drawn as a quad of four vertices that the
// vertex shader widens to a fixed width in pixels, whatever the zoom. The
// fragment shader softens its long edges over one pixel (the anti-aliasing),
// and writes premultiplied colour, as egui blends.

struct View {
    // The camera's middle, relative to the drawing's origin (world units).
    center: vec2<f32>,
    // The canvas in physical pixels.
    viewport: vec2<f32>,
    // Physical pixels per world unit.
    zoom: f32,
    // Half the quad's width in pixels: half the line plus the soft edge.
    reach: f32,
    // Half the line's width in pixels.
    half_line: f32,
    // 1 when the target stores linear colour (an sRGB format).
    linear_target: u32,
};

@group(0) @binding(0) var<uniform> view: View;

struct Segment {
    @location(0) a: vec2<f32>,
    @location(1) b: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) across: f32,
};

@vertex
fn vs(@builtin(vertex_index) corner: u32, s: Segment) -> Varyings {
    let pa = (s.a - view.center) * view.zoom;
    let pb = (s.b - view.center) * view.zoom;
    let d = pb - pa;
    let len = length(d);
    var dir = vec2<f32>(1.0, 0.0);
    if (len > 1e-4) {
        dir = d / len;
    }
    let normal = vec2<f32>(-dir.y, dir.x);
    // Corners 0 and 2 are at a, 1 and 3 at b; 0 and 1 on one side, 2 and 3 on the other.
    let along = f32(corner & 1u);
    let side = f32(corner >> 1u) * 2.0 - 1.0;
    let p = mix(pa, pb, along) + dir * (along * 2.0 - 1.0) * view.reach + normal * side * view.reach;
    var out: Varyings;
    out.position = vec4<f32>(p / (view.viewport * 0.5), 0.0, 1.0);
    out.across = side * view.reach;
    out.color = s.color;
    return out;
}

@fragment
fn fs(v: Varyings) -> @location(0) vec4<f32> {
    let cover = clamp(view.half_line + 0.5 - abs(v.across), 0.0, 1.0) * v.color.a;
    var rgb = v.color.rgb;
    if (view.linear_target == 1u) {
        rgb = pow(rgb, vec3<f32>(2.2));
    }
    return vec4<f32>(rgb * cover, cover);
}
