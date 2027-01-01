use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::TAU;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub mat_id: f32,
    pub joints: [u16; 4],
    pub weights: [f32; 4],
    pub color: [f32; 4],
}

impl Vertex {
    pub fn new(pos: Vec3, normal: Vec3, uv: Vec2, mat_id: f32) -> Self {
        Self {
            pos: pos.to_array(),
            normal: normal.normalize_or(Vec3::Y).to_array(),
            uv: uv.to_array(),
            mat_id,
            joints: [0; 4],
            weights: [0.0; 4],
            color: [1.0; 4],
        }
    }
}

pub struct MeshBuilder {
    pub verts: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl MeshBuilder {
    pub fn new() -> Self {
        Self {
            verts: Vec::with_capacity(6144),
            indices: Vec::with_capacity(18432),
        }
    }

    /// Generates a surface of revolution around Y with verified outward CCW winding.
    pub fn add_lathe(&mut self, profile: &[(f32, f32)], segs: usize, mat_id: f32, xf: Mat4, inward: bool) {
        let rings = profile.len();
        if rings < 2 {
            return;
        }
        let base = self.verts.len() as u32;
        for r in 0..rings {
            let (rad, y) = profile[r];
            let (r_prev, y_prev) = if r > 0 { profile[r - 1] } else { profile[r] };
            let (r_next, y_next) = if r + 1 < rings { profile[r + 1] } else { profile[r] };
            let dr = r_next - r_prev;
            let dy = y_next - y_prev;
            let mut nr = dy;
            let mut ny = -dr;
            let nl = (nr * nr + ny * ny).sqrt().max(1e-5);
            nr /= nl;
            ny /= nl;
            if inward {
                nr = -nr;
                ny = -ny;
            }
            let v_coord = r as f32 / (rings - 1) as f32;
            for s in 0..=segs {
                let u_coord = s as f32 / segs as f32;
                let a = u_coord * TAU;
                let ca = a.cos();
                let sa = a.sin();
                // Use (cos, y, -sin) so increasing angle advances CCW around +Y
                let p_local = Vec3::new(ca * rad, y, -sa * rad);
                let n_local = Vec3::new(ca * nr, ny, -sa * nr);
                self.verts.push(Vertex::new(
                    xf.transform_point3(p_local),
                    xf.transform_vector3(n_local).normalize_or(Vec3::Y),
                    Vec2::new(u_coord, v_coord),
                    mat_id,
                ));
            }
        }
        let stride = (segs + 1) as u32;
        for r in 0..(rings - 1) as u32 {
            for s in 0..segs as u32 {
                let i00 = base + r * stride + s;
                let i01 = i00 + 1;
                let i10 = base + (r + 1) * stride + s;
                let i11 = i10 + 1;
                if inward {
                    self.indices.push(i00);
                    self.indices.push(i10);
                    self.indices.push(i11);
                    self.indices.push(i00);
                    self.indices.push(i11);
                    self.indices.push(i01);
                } else {
                    // Outward CCW: right = +s, up = +r
                    self.indices.push(i00);
                    self.indices.push(i01);
                    self.indices.push(i11);
                    self.indices.push(i00);
                    self.indices.push(i11);
                    self.indices.push(i10);
                }
            }
        }
    }

    pub fn add_ellipsoid(&mut self, center: Vec3, radii: Vec3, lat: usize, lon: usize, mat_id: f32, xf: Mat4) {
        self.add_deformed_sphere(center, radii, lat, lon, mat_id, xf, |p| p);
    }

    /// Outward-facing CCW sphere/ellipsoid with optional smooth vertex deformation & finite-diff normals.
    pub fn add_deformed_sphere<F>(
        &mut self,
        center: Vec3,
        radii: Vec3,
        lat: usize,
        lon: usize,
        mat_id: f32,
        xf: Mat4,
        deform: F,
    ) where
        F: Fn(Vec3) -> Vec3,
    {
        let base = self.verts.len() as u32;
        let stride = (lon + 1) as u32;
        for i in 0..=lat {
            let v = i as f32 / lat as f32;
            let phi = v * std::f32::consts::PI; // 0 = +Y pole, PI = -Y pole
            let sp = phi.sin();
            let cp = phi.cos();
            for j in 0..=lon {
                let u = j as f32 / lon as f32;
                let theta = u * TAU;
                let ct = theta.cos();
                let st = theta.sin();
                let unit = Vec3::new(sp * ct, cp, -sp * st);
                let shaped = deform(unit);
                let p_local = center + shaped * radii;
                let n_local = (shaped / radii.max(Vec3::splat(1e-4))).normalize_or(unit);
                self.verts.push(Vertex::new(
                    xf.transform_point3(p_local),
                    xf.transform_vector3(n_local).normalize_or(Vec3::Y),
                    Vec2::new(u, v),
                    mat_id,
                ));
            }
        }
        for i in 0..lat as u32 {
            for j in 0..lon as u32 {
                let a = base + i * stride + j;         // top-left
                let b = a + 1;                          // top-right
                let c = base + (i + 1) * stride + j;   // bottom-left
                let d = c + 1;                          // bottom-right
                // Outward CCW viewed from outside: a -> c -> d, a -> d -> b
                self.indices.push(a);
                self.indices.push(d);
                self.indices.push(b);
                self.indices.push(a);
                self.indices.push(c);
                self.indices.push(d);
            }
        }
    }

    pub fn add_ring(&mut self, radius: f32, tube: f32, segs: usize, sides: usize, y: f32, mat_id: f32, xf: Mat4) {
        let base = self.verts.len() as u32;
        let stride = (sides + 1) as u32;
        for i in 0..=segs {
            let u = i as f32 / segs as f32;
            let a = u * TAU;
            let ca = a.cos();
            let sa = a.sin();
            for j in 0..=sides {
                let v = j as f32 / sides as f32;
                let b = v * TAU;
                let cb = b.cos();
                let sb = b.sin();
                let r = radius + tube * cb;
                let p_local = Vec3::new(ca * r, y + tube * sb, -sa * r);
                let n_local = Vec3::new(ca * cb, sb, -sa * cb);
                self.verts.push(Vertex::new(
                    xf.transform_point3(p_local),
                    xf.transform_vector3(n_local).normalize_or(Vec3::Y),
                    Vec2::new(u, v),
                    mat_id,
                ));
            }
        }
        for i in 0..segs as u32 {
            for j in 0..sides as u32 {
                let a = base + i * stride + j;
                let b = a + 1;
                let c = base + (i + 1) * stride + j;
                let d = c + 1;
                self.indices.push(a);
                self.indices.push(c);
                self.indices.push(d);
                self.indices.push(a);
                self.indices.push(d);
                self.indices.push(b);
            }
        }
    }
}

/// Builds the ornate high-tessellation gothic chalice + deep crimson blood liquid + ruby gems.
pub fn build_chalice_scene(
    yaw: f32,
    fill: f32,
    agitation: f32,
    glow: f32,
    time_s: f32,
) -> MeshBuilder {
    let mut mb = MeshBuilder::new();
    let xf = Mat4::from_rotation_x(0.42) * Mat4::from_rotation_y(yaw);

    // Ornate stepped gothic chalice outer profile (radius, y)
    let outer: &[(f32, f32)] = &[
        (0.01, -0.84),
        (0.46, -0.84),
        (0.48, -0.80),
        (0.42, -0.74),
        (0.36, -0.68),
        (0.18, -0.62),
        (0.13, -0.52),
        (0.095, -0.42),
        (0.125, -0.34),
        (0.195, -0.26), // sculpted knop node
        (0.195, -0.20),
        (0.125, -0.13),
        (0.095, -0.04),
        (0.145, 0.04),
        (0.24, 0.12),
        (0.36, 0.24),
        (0.45, 0.38),
        (0.51, 0.52),
        (0.54, 0.62),
        (0.57, 0.66),
        (0.53, 0.68),
    ];
    mb.add_lathe(outer, 56, 0.0, xf, false);

    // Inner gold bowl wall
    let inner: &[(f32, f32)] = &[
        (0.53, 0.68),
        (0.50, 0.62),
        (0.46, 0.50),
        (0.39, 0.34),
        (0.27, 0.18),
        (0.12, 0.08),
    ];
    mb.add_lathe(inner, 48, 0.0, xf, true);

    // Filigree rings on base, knop, collar, and rim
    mb.add_ring(0.43, 0.017, 48, 8, -0.75, 7.0, xf);
    mb.add_ring(0.205, 0.019, 40, 8, -0.23, 0.0, xf);
    mb.add_ring(0.16, 0.017, 36, 8, 0.04, 7.0, xf);
    mb.add_ring(0.535, 0.022, 56, 10, 0.66, 0.0, xf);

    // Four deep ruby cabochons around the knop & collar
    for k in 0..4 {
        let a = (k as f32) * TAU * 0.25;
        let knop_p = Vec3::new(a.cos() * 0.21, -0.23, -a.sin() * 0.21);
        mb.add_ellipsoid(knop_p, Vec3::new(0.044, 0.044, 0.044), 10, 10, 3.0, xf);
        let a2 = a + TAU * 0.125;
        let bowl_p = Vec3::new(a2.cos() * 0.455, 0.36, -a2.sin() * 0.455);
        mb.add_ellipsoid(bowl_p, Vec3::new(0.042, 0.056, 0.042), 10, 10, 3.0, xf);
    }

    // Animated deep crimson blood liquid surface rising with `fill`
    let f = fill.clamp(0.0, 1.0);
    let liq_y = 0.14 + f * 0.49;
    let liq_rad = 0.19 + f * 0.31;
    let ag = agitation.clamp(0.0, 1.0);
    let rings = 12usize;
    let segs = 56usize;
    let base = mb.verts.len() as u32;
    for r in 0..=rings {
        let rf = r as f32 / rings as f32;
        let rad = rf * liq_rad;
        for s in 0..=segs {
            let uf = s as f32 / segs as f32;
            let a = uf * TAU;
            let slosh = (a * 2.0 + time_s * (3.0 + ag * 4.5)).sin() * (0.010 + ag * 0.022) * rf;
            let ripple = (rf * 20.0 - time_s * (4.0 + ag * 6.0)).sin() * (0.006 + ag * 0.014);
            let p_local = Vec3::new(a.cos() * rad, liq_y + slosh + ripple, -a.sin() * rad);
            let n_local = Vec3::new(0.0, 1.0, 0.0);
            mb.verts.push(Vertex::new(
                xf.transform_point3(p_local),
                xf.transform_vector3(n_local).normalize_or(Vec3::Y),
                Vec2::new(uf, rf),
                2.0,
            ));
        }
    }
    let stride = (segs + 1) as u32;
    for r in 0..rings as u32 {
        for s in 0..segs as u32 {
            let i00 = base + r * stride + s;
            let i01 = i00 + 1;
            let i10 = base + (r + 1) * stride + s;
            let i11 = i10 + 1;
            // Facing +Y upward (CCW viewed from above)
            mb.indices.push(i00);
            mb.indices.push(i10);
            mb.indices.push(i11);
            mb.indices.push(i00);
            mb.indices.push(i11);
            mb.indices.push(i01);
        }
    }

    // Effervescent blood droplets & rising golden ember dust motes
    for i in 0..9 {
        let seed = i as f32 * 1.618;
        let ang = seed * TAU + time_s * (0.4 + ag * 0.7);
        let cycle = ((time_s * (0.45 + ag * 0.65) + seed * 0.73).fract()).max(0.0);
        let br = 0.05 + (seed.sin().abs()) * (liq_rad * 0.62);
        let by = liq_y + 0.02 + cycle * (0.24 + ag * 0.22);
        let bsize = (1.0 - cycle) * (0.020 + ag * 0.015);
        if bsize > 0.004 {
            mb.add_ellipsoid(Vec3::new(ang.cos() * br, by, -ang.sin() * br), Vec3::splat(bsize), 8, 8, 3.0, xf);
        }
    }
    for i in 0..12 {
        let seed = i as f32 * 2.39996;
        let ang = seed + time_s * 0.35;
        let rad = 0.60 + (seed * 3.1).sin() * 0.14;
        let cycle = (time_s * 0.22 + seed * 0.41).fract();
        let ey = -0.65 + cycle * 1.55;
        let es = (cycle * std::f32::consts::PI).sin() * 0.018;
        if es > 0.003 {
            mb.add_ellipsoid(Vec3::new(ang.cos() * rad, ey, -ang.sin() * rad), Vec3::splat(es), 6, 6, 6.0, xf);
        }
    }

    if glow > 0.02 {
        let ring_r = 0.62 + (1.0 - glow) * 0.24;
        mb.add_ring(ring_r, 0.014 * glow + 0.004, 56, 8, 0.66, 6.0, xf);
    }

    mb
}

/// Builds a sleek, dramatic, properly-wound Gothic Vampire Relic Bust / Visage
/// driven by the Animation Director (breathing, bowed-sleep -> regal-awake lift,
/// sealed eyelids -> wide glowing crimson/gold eyes, secondary collar/hair sway).
pub fn build_vampire_scene(
    awaken: f32,
    breath: f32,
    eyelid: f32,
    head_pitch: f32,
    eye_glow: f32,
    sway: f32,
    time_s: f32,
) -> MeshBuilder {
    let mut mb = MeshBuilder::new();
    let awk = awaken.clamp(0.0, 1.0);
    let open = eyelid.clamp(0.0, 1.0);
    let br_y = breath.sin() * (0.016 + 0.012 * awk);

    let root_xf = Mat4::from_translation(Vec3::new(0.0, -0.16 + br_y, 0.0))
        * Mat4::from_rotation_y((time_s * 0.42).sin() * (0.06 + 0.08 * awk));

    // Heavy obsidian velvet shoulder mantle & high tapered gothic cowl
    mb.add_ellipsoid(Vec3::new(0.0, -0.50, -0.04), Vec3::new(0.82, 0.38, 0.40), 20, 28, 1.0, root_xf);
    // Deep oxblood velvet inner chest gorget
    mb.add_ellipsoid(Vec3::new(0.0, -0.34, 0.14), Vec3::new(0.28, 0.30, 0.22), 14, 18, 3.0, root_xf);
    // Antique gold collar brooch + blood ruby gem + filigree ring
    mb.add_ring(0.20, 0.013, 36, 8, -0.16, 0.0, root_xf * Mat4::from_rotation_x(0.28));
    mb.add_ellipsoid(Vec3::new(0.0, -0.19, 0.30), Vec3::new(0.052, 0.070, 0.032), 10, 12, 0.0, root_xf);
    mb.add_ellipsoid(Vec3::new(0.0, -0.19, 0.322), Vec3::new(0.028, 0.042, 0.020), 10, 10, 3.0, root_xf);

    // Sweeping upturned Dracula collar wings (deep obsidian outside, oxblood lining inside, gold rim)
    let collar_xf = root_xf * Mat4::from_translation(Vec3::new(0.0, -0.04, -0.14));
    for side in [-1.0_f32, 1.0_f32] {
        let wing_xf = collar_xf
            * Mat4::from_rotation_y(side * 0.48)
            * Mat4::from_rotation_z(-side * 0.26)
            * Mat4::from_rotation_x(-0.14);
        mb.add_ellipsoid(Vec3::new(side * 0.28, 0.30, -0.08), Vec3::new(0.26, 0.48, 0.038), 14, 16, 1.0, wing_xf);
        mb.add_ellipsoid(Vec3::new(side * 0.26, 0.28, -0.055), Vec3::new(0.22, 0.42, 0.024), 12, 14, 3.0, wing_xf);
        mb.add_ellipsoid(Vec3::new(side * 0.46, 0.34, -0.05), Vec3::new(0.016, 0.34, 0.020), 8, 8, 0.0, wing_xf);
    }

    // Neck pedestal
    mb.add_lathe(&[(0.155, -0.24), (0.125, -0.04), (0.115, 0.14)], 32, 4.0, root_xf, false);

    // Head bone (sleeping bowed gently -> awakening lifts face toward viewer)
    let pitch = head_pitch + (1.0 - awk) * 0.34;
    let head_yaw = (time_s * 0.50).sin() * (0.04 + 0.09 * awk);
    let head_xf = root_xf
        * Mat4::from_translation(Vec3::new(0.0, 0.14, 0.04))
        * Mat4::from_rotation_y(head_yaw)
        * Mat4::from_rotation_x(pitch)
        * Mat4::from_translation(Vec3::new(0.0, 0.24, 0.0));

    // Smooth carved vampire visage / marble bust head (strict outward CCW)
    mb.add_deformed_sphere(Vec3::ZERO, Vec3::new(0.26, 0.34, 0.28), 28, 36, 4.0, head_xf, |u| {
        let mut p = u;
        if p.y < 0.0 {
            let t = (-p.y).clamp(0.0, 1.0);
            p.x *= 1.0 - t * 0.36;
            p.z *= 1.0 - t * 0.08;
            if p.z > 0.0 {
                p.z += t * 0.09 * (1.0 - p.x.abs());
            }
        }
        // Refined cheekbones
        let cheek = (-((p.y + 0.04) / 0.20).powi(2)).exp() * p.z.max(0.0);
        p.x *= 1.0 + cheek * 0.10;
        // Subtle nose ridge built right into the sculpture
        if p.z > 0.5 && p.y > -0.25 && p.y < 0.22 {
            let nx = (-((p.x) / 0.16).powi(2)).exp();
            let ny = (-((p.y + 0.05) / 0.20).powi(2)).exp();
            p.z += nx * ny * 0.16;
        }
        // Sunken eye socket wells
        if p.z > 0.45 && p.y > 0.02 && p.y < 0.26 {
            let ex = (-((p.x.abs() - 0.35) / 0.18).powi(2)).exp();
            let ey = (-((p.y - 0.14) / 0.10).powi(2)).exp();
            p.z -= ex * ey * 0.14;
        }
        p
    });

    // Dark crimson sculpted lips (cleanly recessed onto lower face)
    mb.add_ellipsoid(Vec3::new(0.0, -0.155, 0.258), Vec3::new(0.068, 0.015, 0.022), 8, 12, 3.0, head_xf);

    // Sweeping obsidian hair crown & draped side locks framing the face cleanly
    mb.add_ellipsoid(Vec3::new(0.0, 0.12, -0.055), Vec3::new(0.285, 0.295, 0.295), 20, 28, 1.0, head_xf);
    mb.add_ellipsoid(Vec3::new(0.0, -0.02, -0.19), Vec3::new(0.30, 0.36, 0.20), 16, 22, 1.0, head_xf);
    for side in [-1.0_f32, 1.0_f32] {
        let lock_sway = sway * 0.07 * side + (time_s * 1.6 + side).sin() * 0.022;
        let lock_xf = head_xf
            * Mat4::from_translation(Vec3::new(side * 0.245, 0.08, -0.02))
            * Mat4::from_rotation_z(lock_sway + side * 0.10);
        mb.add_ellipsoid(Vec3::new(0.0, -0.22, 0.0), Vec3::new(0.072, 0.34, 0.12), 12, 14, 1.0, lock_xf);
    }

    // Aristocratic silver circlet tiara with central blood ruby
    mb.add_ring(0.248, 0.011, 44, 8, 0.18, 7.0, head_xf * Mat4::from_rotation_x(-0.14));
    mb.add_ellipsoid(Vec3::new(0.0, 0.21, 0.258), Vec3::new(0.024, 0.042, 0.020), 8, 10, 3.0, head_xf);

    // Eyes: razor-sharp glowing crimson/gold irises + smooth obsidian/marble eyelids
    for side in [-1.0_f32, 1.0_f32] {
        let eye_c = Vec3::new(side * 0.092, 0.046, 0.236);
        // Dark socket rim
        mb.add_ellipsoid(Vec3::new(eye_c.x, eye_c.y, eye_c.z - 0.008), Vec3::new(0.048, 0.028, 0.020), 10, 12, 1.0, head_xf);
        // Glowing iris scales open cleanly as `open` goes 0 -> 1
        let iris_h = 0.002 + open * 0.019;
        mb.add_ellipsoid(
            Vec3::new(eye_c.x, eye_c.y, eye_c.z + 0.008),
            Vec3::new(0.036, iris_h, 0.018),
            10,
            12,
            5.0,
            head_xf,
        );
        // Closed/parting upper eyelid shadow arc
        let lid_y = eye_c.y + 0.004 + open * 0.020;
        let lid_h = (0.024 - open * 0.014).max(0.006);
        mb.add_ellipsoid(
            Vec3::new(eye_c.x, lid_y, eye_c.z + 0.016),
            Vec3::new(0.044, lid_h, 0.016),
            8,
            10,
            4.0,
            head_xf,
        );
        // Arched dark brow
        let brow_xf = head_xf * Mat4::from_rotation_z(-side * (0.14 - open * 0.04));
        mb.add_ellipsoid(
            Vec3::new(side * 0.096, 0.096 + open * 0.008, 0.246),
            Vec3::new(0.056, 0.009, 0.016),
            6,
            8,
            1.0,
            brow_xf,
        );
    }

    // Floating crimson & gold awakening embers
    if eye_glow > 0.05 {
        for i in 0..14 {
            let seed = i as f32 * 2.137;
            let ang = seed + time_s * (0.28 + awk * 0.35);
            let rad = 0.60 + (seed * 2.7).sin() * 0.16;
            let cycle = (time_s * 0.18 + seed * 0.37).fract();
            let ey = -0.60 + cycle * 1.45;
            let es = (cycle * std::f32::consts::PI).sin() * 0.018 * (0.5 + 0.5 * awk);
            if es > 0.003 {
                let mat = if i % 2 == 0 { 3.0 } else { 6.0 };
                mb.add_ellipsoid(Vec3::new(ang.cos() * rad, ey, -ang.sin() * rad * 0.5), Vec3::splat(es), 6, 6, mat, root_xf);
            }
        }
    }

    mb
}
