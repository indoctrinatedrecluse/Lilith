// Lilith M2 WGSL Shader — Deep Gothic PBR-inspired Blinn-Phong + Fresnel + Blood Liquid + Emissive
// Renders into Bgra8UnormSrgb (hardware encodes linear -> sRGB once, matching Blood's D3D12 SRV).

struct FrameUniforms {
    view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,       // xyz = camera world pos, w = time_s
    params_a: vec4<f32>,      // x = fill/awaken, y = agitation/eyelid, z = glow/eye_glow, w = mode (0=chalice, 1=vampire)
    params_b: vec4<f32>,      // x = key_intensity, y = rim_intensity, z = bg_hue, w = unused
};

@group(0) @binding(0)
var<uniform> u: FrameUniforms;

struct BoneUniforms {
    matrices: array<mat4x4<f32>, 1024>,
};

@group(0) @binding(1)
var<uniform> bones: BoneUniforms;

@group(1) @binding(0)
var base_color_texture: texture_2d<f32>;
@group(1) @binding(1)
var base_color_sampler: sampler;

struct BgOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn bg_vs(@builtin(vertex_index) vid: u32) -> BgOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    let p = positions[vid];
    var out: BgOut;
    out.pos = vec4<f32>(p, 0.9999, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

@fragment
fn bg_fs(inp: BgOut) -> @location(0) vec4<f32> {
    let centered = inp.uv * 2.0 - vec2<f32>(1.0, 1.0);
    let d2 = dot(centered, centered);
    let radius = length(centered);
    let t = u.cam_pos.w;
    let flicker = 0.93 + 0.07 * sin(t * 7.3) * sin(t * 3.1 + 1.2);
    let glow = clamp(1.0 - d2 * 0.85, 0.0, 1.0);
    let halo = pow(clamp(1.0 - abs(radius - 0.54) * 3.8, 0.0, 1.0), 2.0);
    let mode = u.params_a.w;

    // True linear dark obsidian-cathedral backdrop
    let base = vec3<f32>(0.0025, 0.0012, 0.0020);
    var core_col = vec3<f32>(0.075, 0.004, 0.008);
    var halo_col = vec3<f32>(0.08, 0.042, 0.012);
    var aura = vec3<f32>(0.0);
    var arch_tint = 0.0;
    var bg_flicker = flicker;
    if (mode > 0.5) {
        let awk = clamp(u.params_a.x, 0.0, 1.0);
        let eg = clamp(u.params_a.z, 0.0, 1.0);
        let wake = smoothstep(0.16, 0.94, awk);
        let ember = pow(eg, 1.6);
        let blaze = pow(eg, 3.2);
        let pulse = 0.86 + 0.14 * sin(t * 2.2) * smoothstep(0.12, 0.90, eg);
        let sleep_col = vec3<f32>(0.008, 0.013, 0.034);
        let wake_col = vec3<f32>(0.075, 0.0035, 0.009);
        // Crimson darkness blooms with the eyes: embers at Stir, a blazing aura at Awaken.
        core_col = mix(sleep_col, wake_col, wake) * (1.0 + ember * 0.8 + blaze * 2.0)
            + vec3<f32>(0.07, 0.003, 0.008) * (ember * 0.45 + blaze * 1.2);
        // Wide crimson halo behind the figure.
        let aura_ring = pow(clamp(1.0 - abs(radius - 0.40) * 2.2, 0.0, 1.0), 2.0);
        let ring = aura_ring * (0.35 + 0.65 * wake);
        aura += vec3<f32>(0.06, 0.0025, 0.006) * ring * (ember * 0.45 + blaze * 1.15) * pulse;
        aura += vec3<f32>(0.10, 0.003, 0.008) * pow(glow, 1.5) * (ember * 0.08 + blaze * 0.22) * pulse;
        halo_col = mix(vec3<f32>(0.08, 0.042, 0.012), vec3<f32>(0.28, 0.008, 0.018), wake * 0.40 + ember * 0.60);
        arch_tint = wake * 0.35 + ember * 0.65;
        bg_flicker = mix(flicker, pulse, 0.65);
    }

    // Subtle pointed gothic cathedral arch rib lighting behind the relic
    let ax = abs(centered.x);
    let arch_y = 0.68 - 1.15 * pow(ax, 1.5);
    let arch_glow = smoothstep(0.055, 0.0, abs(centered.y + 0.14 - arch_y)) * (1.0 - smoothstep(0.55, 0.88, ax));

    let comp_flash = u.params_a.z * (1.0 - mode);
    let dither = fract(sin(dot(inp.uv, vec2<f32>(12.9898, 78.233))) * 43758.5453) - 0.5;
    let col = base
        + core_col * (glow * glow * bg_flicker)
        + halo_col * (halo * (0.25 + 0.45 * arch_tint) + arch_glow * 0.35 * (0.65 + 0.55 * arch_tint))
        + aura
        + vec3<f32>(0.24, 0.12, 0.03) * (comp_flash * glow * 0.55)
        + vec3<f32>(dither * 0.004);
    return vec4<f32>(col, 1.0);
}

// -----------------------------------------------------------------------------
// 3D Hero Mesh Pass (strict linear RGB)
//   0 = Antique Gold metal
//   1 = Dark Obsidian / Velvet cloak / hair
//   2 = Crimson Blood Liquid (animated ripples + deep subsurface glow)
//   3 = Faceted Deep Ruby Cabochon / Oxblood velvet
//   4 = Cool Aristocratic Marble-Pale Skin
//   5 = Vampire Glowing Crimson/Gold Iris
//   6 = Golden Ember / Completion Flourish Ring
//   7 = Burnished Silver Filigree / Tiara
// -----------------------------------------------------------------------------

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) mat_id: f32,
    @location(4) joints: vec4<u32>,
    @location(5) weights: vec4<f32>,
    @location(6) color: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) mat_id: f32,
    @location(4) color: vec4<f32>,
};

@vertex
fn mesh_vs(inp: VsIn) -> VsOut {
    var out: VsOut;
    var world = vec4<f32>(inp.pos, 1.0);
    var normal = inp.normal;
    let weight_total = dot(inp.weights, vec4<f32>(1.0));
    if weight_total > 0.0001 {
        var skin = mat4x4<f32>(
            vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0)
        );
        skin += bones.matrices[inp.joints.x] * inp.weights.x;
        skin += bones.matrices[inp.joints.y] * inp.weights.y;
        skin += bones.matrices[inp.joints.z] * inp.weights.z;
        skin += bones.matrices[inp.joints.w] * inp.weights.w;
        world = skin * world;
        normal = (skin * vec4<f32>(normal, 0.0)).xyz;
    }
    out.clip_pos = u.view_proj * world;
    out.world_pos = world.xyz;
    out.world_n = normalize(normal);
    out.uv = inp.uv;
    out.mat_id = inp.mat_id;
    out.color = inp.color;
    return out;
}

@fragment
fn mesh_fs(inp: VsOut) -> @location(0) vec4<f32> {
    let t = u.cam_pos.w;
    var n = normalize(inp.world_n);
    let v = normalize(u.cam_pos.xyz - inp.world_pos);
    let mat = inp.mat_id;

    let flicker = 0.92 + 0.08 * sin(t * 8.1) * cos(t * 4.7);
    let key_dir = normalize(vec3<f32>(0.55, 0.72, 0.68));
    let key_col = vec3<f32>(1.00, 0.78, 0.44) * (u.params_b.x * flicker);

    let fill_dir = normalize(vec3<f32>(-0.78, 0.36, 0.38));
    let fill_col = vec3<f32>(0.18, 0.24, 0.48) * 0.65;

    let rim_dir = normalize(vec3<f32>(-0.25, 0.28, -0.92));
    let rim_col = vec3<f32>(0.85, 0.045, 0.075) * u.params_b.y;

    let ndv = clamp(dot(n, v), 0.0, 1.0);
    let fresnel = pow(1.0 - ndv, 3.2);

    var albedo = vec3<f32>(0.68, 0.42, 0.10);
    var spec_pow = 56.0;
    var spec_strength = 1.0;
    var emissive = vec3<f32>(0.0);
    var metallic = 0.0;

    if (mat >= 9.5) {
        // 10: eyes — emissive mask packed in alpha + iris mask, ignites crimson with awakening
        let tex = textureSample(base_color_texture, base_color_sampler, inp.uv);
        albedo = tex.rgb * inp.color.rgb;
        let luma = dot(tex.rgb, vec3<f32>(0.299, 0.587, 0.114));
        let iris = 1.0 - smoothstep(0.08, 0.42, luma);
        let eye_glow = clamp(u.params_a.z, 0.0, 1.0);
        let ember = eye_glow * eye_glow;
        let blazing = ember * eye_glow;
        let pulse = 0.86 + 0.14 * sin(t * 3.8) * smoothstep(0.30, 0.95, eye_glow);
        let ramp = ember * (0.25 + 0.75 * eye_glow);
        let mask = iris * 0.85 + tex.a * 2.2;
        emissive = vec3<f32>(2.7, 0.022, 0.050) * mask * ramp * pulse
            + vec3<f32>(1.2, 0.22, 0.10) * (tex.a * 0.8 + iris * 0.35) * blazing
                * (0.72 + 0.28 * sin(t * 7.1)) * smoothstep(0.55, 1.0, eye_glow);
        spec_pow = 64.0;
        spec_strength = 0.9;
    } else if (mat >= 8.5) {
        // 9: alpha-tested textured (hair strands, lashes, cutout cloth)
        let tex = textureSample(base_color_texture, base_color_sampler, inp.uv);
        if (tex.a * inp.color.a < 0.42) {
            discard;
        }
        albedo = tex.rgb * inp.color.rgb;
        spec_pow = 44.0;
        spec_strength = 0.75;
    } else if (mat >= 7.5) {
        // 8: opaque textured, or tint-only when the material has no usable base-color map
        albedo = textureSample(base_color_texture, base_color_sampler, inp.uv).rgb * inp.color.rgb;
        spec_pow = 44.0;
        spec_strength = 0.75;
    } else if (mat < 0.5) {
        // 0: Rich antique hammered gold (true linear RGB)
        let patina = 0.86 + 0.14 * sin(inp.uv.x * 28.0 + inp.uv.y * 16.0);
        albedo = vec3<f32>(0.76, 0.46, 0.11) * patina;
        spec_pow = 72.0;
        spec_strength = 1.85;
        metallic = 0.88;
        emissive = vec3<f32>(0.14, 0.07, 0.01) * u.params_a.z * (1.0 - u.params_a.w);
    } else if (mat < 1.5) {
        // 1: Deep obsidian velvet cloak & hair
        albedo = vec3<f32>(0.008, 0.004, 0.007);
        spec_pow = 28.0;
        spec_strength = 0.25;
        // Faint crimson-velvet grazing rim
        emissive = vec3<f32>(0.032, 0.003, 0.006) * pow(1.0 - ndv, 2.8);
    } else if (mat < 2.5) {
        // 2: Deep glossy crimson blood liquid with multi-octave ripple normal
        let ag = u.params_a.y;
        let p = inp.world_pos.xz;
        let r = length(p);
        let w_speed = 3.2 + ag * 5.2;
        let w_amp = 0.14 + ag * 0.34;
        let dx = cos(r * 26.0 - t * w_speed) * w_amp + cos(p.x * 18.0 + t * 2.9) * (w_amp * 0.5);
        let dz = sin(r * 26.0 - t * w_speed) * w_amp + sin(p.y * 20.0 - t * 2.3) * (w_amp * 0.5);
        n = normalize(vec3<f32>(-dx, 1.0, -dz));

        let ndv_l = clamp(dot(n, v), 0.0, 1.0);
        let fr_l = pow(1.0 - ndv_l, 2.6);
        let deep = vec3<f32>(0.085, 0.0012, 0.0028);
        let bright = vec3<f32>(0.42, 0.006, 0.012);
        let wave = 0.5 + 0.5 * sin(r * 22.0 - t * w_speed);
        albedo = mix(deep, bright, clamp(wave * 0.65 + (1.0 - r * 1.4) * 0.35, 0.0, 1.0));
        spec_pow = 128.0;
        spec_strength = 2.6;
        // Deep wine-crimson subsurface luminescence (NOT pink!)
        emissive = vec3<f32>(0.16, 0.0025, 0.0045) * (0.45 + 0.55 * ag)
                 + vec3<f32>(0.48, 0.06, 0.02) * fr_l * 0.45
                 + vec3<f32>(0.55, 0.10, 0.02) * u.params_a.z * 0.55;
    } else if (mat < 3.5) {
        // 3: Deep oxblood ruby cabochon / crimson velvet lining
        albedo = vec3<f32>(0.18, 0.003, 0.008);
        spec_pow = 120.0;
        spec_strength = 2.2;
        emissive = vec3<f32>(0.10, 0.001, 0.003) * (0.5 + 0.8 * fresnel);
    } else if (mat < 4.5) {
        // 4: Carved pale gothic marble / vampire porcelain skin
        albedo = vec3<f32>(0.38, 0.33, 0.34);
        spec_pow = 36.0;
        spec_strength = 0.36;
        emissive = vec3<f32>(0.045, 0.004, 0.008) * (fresnel * (0.25 + 0.95 * u.params_a.x));
    } else if (mat < 5.5) {
        // 5: Vampire glowing crimson -> molten amber eye slit/iris
        let eg = clamp(u.params_a.z, 0.0, 1.0);
        let ember = eg * eg;
        let blazing = ember * eg;
        let pulse = 0.86 + 0.14 * sin(t * 5.2);
        albedo = vec3<f32>(0.65, 0.015, 0.02);
        spec_pow = 128.0;
        spec_strength = 2.4;
        let core = vec3<f32>(1.0, 0.04, 0.02) * (ember * (0.25 + 0.75 * eg) * pulse * 2.2);
        let amber = vec3<f32>(1.0, 0.45, 0.04) * (blazing * pulse * 1.1);
        emissive = vec3<f32>(0.03, 0.001, 0.002) + core + amber;
    } else if (mat < 6.5) {
        // 6: Golden candle ember mote / completion flourish halo
        let pulse = 0.72 + 0.28 * sin(t * 6.0 + inp.uv.x * 12.0);
        albedo = vec3<f32>(0.95, 0.56, 0.12);
        emissive = vec3<f32>(0.95, 0.48, 0.08) * (0.95 * pulse + u.params_a.z * 0.8);
    } else {
        // 7: Dark burnished silver filigree / tiara / fangs
        albedo = vec3<f32>(0.54, 0.56, 0.62);
        spec_pow = 84.0;
        spec_strength = 1.6;
        metallic = 0.90;
    }

    let h_key = normalize(key_dir + v);
    let h_fill = normalize(fill_dir + v);
    let ndl_key = clamp(dot(n, key_dir), 0.0, 1.0);
    let ndl_fill = clamp(dot(n, fill_dir), 0.0, 1.0);
    let ndl_rim = clamp(dot(n, rim_dir), 0.0, 1.0);
    let spec_k = pow(clamp(dot(n, h_key), 0.0, 1.0), spec_pow) * spec_strength;
    let spec_f = pow(clamp(dot(n, h_fill), 0.0, 1.0), spec_pow * 0.6) * (spec_strength * 0.30);

    let spec_tint = mix(vec3<f32>(1.0), albedo, metallic);
    let ambient = albedo * 0.075;
    let diffuse = albedo * (ndl_key * key_col + ndl_fill * fill_col) * (1.0 - metallic * 0.58);
    let specular = spec_tint * (spec_k * key_col + spec_f * fill_col);
    let rim = (rim_col * (0.20 + 0.80 * ndl_rim) + key_col * 0.12) * fresnel * (0.55 + 0.65 * metallic);

    var color = ambient + diffuse + specular + rim + emissive;
    color = color / (vec3<f32>(1.0) + color * 0.55);
    if (u.params_a.w > 0.5) {
        let eg = clamp(u.params_a.z, 0.0, 1.0);
        let bloom = pow(eg, 2.6);
        color += vec3<f32>(0.07, 0.003, 0.009) * bloom * (0.25 + fresnel * 1.1);
    }
    return vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
