//! Procedural terrain for the Misty Valley: deterministic height + colour field, chunked meshes with LOD,
//! water surface, and the painted world-map image.

use crate::layout::*;
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::math::{vec2, vec3, Vec2, Vec3};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::VisibilityRange;

pub const STEP: f32 = 2.0;
pub const CHUNK: f32 = 64.0;

// ----------------------------------------------------------------------------------------- noise
#[inline]
fn hash(ix: i32, iz: i32, seed: u32) -> u32 {
    let mut h = (ix as u32).wrapping_mul(0x8da6_b343) ^ (iz as u32).wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    h
}

#[inline]
fn grad(ix: i32, iz: i32, seed: u32, dx: f32, dz: f32) -> f32 {
    let a = (hash(ix, iz, seed) & 0xffff) as f32 / 65535.0 * std::f32::consts::TAU;
    a.cos() * dx + a.sin() * dz
}

/// 2D gradient noise in roughly [-1, 1].
pub fn noise(x: f32, z: f32, seed: u32) -> f32 {
    let x0 = x.floor();
    let z0 = z.floor();
    let fx = x - x0;
    let fz = z - z0;
    let (ix, iz) = (x0 as i32, z0 as i32);
    let u = fx * fx * fx * (fx * (fx * 6.0 - 15.0) + 10.0);
    let v = fz * fz * fz * (fz * (fz * 6.0 - 15.0) + 10.0);
    let a = grad(ix, iz, seed, fx, fz);
    let b = grad(ix + 1, iz, seed, fx - 1.0, fz);
    let c = grad(ix, iz + 1, seed, fx, fz - 1.0);
    let d = grad(ix + 1, iz + 1, seed, fx - 1.0, fz - 1.0);
    let ab = a + (b - a) * u;
    let cd = c + (d - c) * u;
    (ab + (cd - ab) * v) * 1.41
}

pub fn fbm(x: f32, z: f32, octaves: u32, seed: u32) -> f32 {
    let mut amp = 0.5;
    let mut f = 1.0;
    let mut sum = 0.0;
    for o in 0..octaves {
        sum += noise(x * f, z * f, seed.wrapping_add(o * 101)) * amp;
        f *= 2.03;
        amp *= 0.5;
    }
    sum
}

#[inline]
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Stair ramp height and the parameter along the stair (0 bottom .. 1 top) plus perpendicular distance.
pub fn stair_param(p: Vec2) -> (f32, f32, f32) {
    let (d, t) = seg_dist(p, STAIR_BOTTOM, STAIR_TOP);
    let h = lerp(VILLAGE.flat.unwrap() + 0.3, MONASTERY.flat.unwrap(), t);
    (h, t, d)
}

/// Analytic terrain height (before grid sampling).
pub fn height_fn(x: f32, z: f32) -> f32 {
    let p = vec2(x, z);
    let r = p.length();
    // rolling valley floor
    let mut h = 8.0 + fbm(x * 0.0045, z * 0.0045, 4, 11) * 16.0 + fbm(x * 0.03, z * 0.03, 2, 12) * 1.2;
    // rolling hills between the settlements (kept away from flattened sites and roads)
    let mut hill_mask = 1.0f32;
    for s in SITES.iter() {
        if s.flat.is_some() || s.id == "lake" {
            hill_mask = hill_mask.min(smoothstep(s.radius * 1.1, s.radius * 2.2, p.distance(s.pos)));
        }
    }
    let ridged = 1.0 - (fbm(x * 0.009, z * 0.009, 4, 19)).abs() * 2.0;
    h += hill_mask * (ridged.max(0.0).powf(2.0) * 15.0 + fbm(x * 0.016, z * 0.016, 3, 20).max(0.0) * 10.0);

    // mountain rim that encloses the valley (world boundary)
    let rn = r + fbm(x * 0.008, z * 0.008, 3, 13) * 70.0;
    let rim = smoothstep(360.0, 560.0, rn);
    let peaks = 0.65 + 0.35 * (fbm(x * 0.011, z * 0.011, 5, 14).abs() * 2.0).min(1.0);
    h += rim * rim * 190.0 * peaks;

    // massif behind the monastery
    let dm = p.distance(vec2(35.0, -440.0));
    h += 150.0 * (1.0 - smoothstep(30.0, 260.0, dm)).powf(1.6) * (0.85 + 0.3 * fbm(x * 0.02, z * 0.02, 3, 15));

    // ridge spine carrying the stair, rising to the monastery plateau
    let (ramp, t, d) = stair_param(p);
    let width = lerp(70.0, 150.0, t) * (1.0 + 0.35 * fbm(x * 0.013, z * 0.013, 3, 23));
    let ridge = (ramp + 6.0 * t) * (1.0 - smoothstep(0.0, width, d)).powf(1.3) + fbm(x * 0.03, z * 0.03, 3, 24) * 6.0 * smoothstep(8.0, 30.0, d);
    let extend = 1.0 - smoothstep(0.0, 0.08, -((p - STAIR_BOTTOM).dot((STAIR_TOP - STAIR_BOTTOM).normalize())) / 300.0);
    h = h.max(ridge * extend);

    // monastery peak
    let dmon = p.distance(MONASTERY.pos);
    let peak = 80.0 * (1.0 - smoothstep(55.0, 170.0, dmon)).powf(1.1);
    h = h.max(peak);

    // hills: ridge camp, watchtower, fortress basin rim
    let dc = p.distance(CAMP.pos);
    h += 22.0 * (1.0 - smoothstep(20.0, 130.0, dc)).powf(1.5);
    let dw = p.distance(WATCHTOWER.pos);
    h += 26.0 * (1.0 - smoothstep(10.0, 120.0, dw)).powf(1.4);
    let df = p.distance(FORTRESS.pos);
    h += 18.0 * smoothstep(60.0, 95.0, df) * (1.0 - smoothstep(95.0, 180.0, df));

    // stone forest: rugged
    let ds = p.distance(STONE_FOREST.pos);
    h += (1.0 - smoothstep(40.0, 140.0, ds)) * (fbm(x * 0.05, z * 0.05, 3, 16).abs() * 6.0);

    // terrace farms: stepped
    let dfa = p.distance(FARMS.pos);
    let farm_w = 1.0 - smoothstep(FARMS.radius * 0.7, FARMS.radius, dfa);
    if farm_w > 0.0 {
        let steps = ((h - 6.0) / 1.6).round() * 1.6 + 6.0;
        h = lerp(h, steps, farm_w * 0.85);
    }

    // flatten plateaus
    for s in SITES.iter() {
        if let Some(fh) = s.flat {
            let d = p.distance(s.pos);
            let w = 1.0 - smoothstep(s.radius * 0.82, s.radius * 1.3, d);
            if w > 0.0 {
                h = lerp(h, fh, w);
            }
        }
    }

    // lake bowl
    let dl = p.distance(LAKE.pos);
    let lake_w = 1.0 - smoothstep(LAKE.radius * 0.55, LAKE.radius * 1.15, dl + fbm(x * 0.03, z * 0.03, 2, 17) * 14.0);
    if lake_w > 0.0 {
        h = lerp(h, WATER_Y - 1.4, lake_w);
    }
    // island
    let di = p.distance(ISLAND.pos);
    let isl = 1.0 - smoothstep(ISLAND.radius * 0.6, ISLAND.radius * 1.4, di);
    if isl > 0.0 {
        h = lerp(h, ISLAND.flat.unwrap(), isl);
    }

    // river channel
    let (dr, si, _) = polyline_dist(p, &RIVER);
    let widen = if si <= 1 { 0.6 } else { 1.0 };
    let rw = RIVER_HALF_WIDTH * widen;
    let bank = 1.0 - smoothstep(rw * 0.55, rw * 1.9, dr + fbm(x * 0.05, z * 0.05, 2, 18) * 2.0);
    if bank > 0.0 {
        h = lerp(h, WATER_Y - 1.15, bank);
    }

    // stair corridor
    if t > 0.0 && t < 1.0 {
        let cw = 1.0 - smoothstep(STAIR_HALF_WIDTH, STAIR_HALF_WIDTH + 3.0, d);
        if cw > 0.0 {
            h = lerp(h, ramp, cw);
        }
    }

    // roads: shallow flattening toward a smoothed height
    for road in ROADS {
        let (rd, _, _) = polyline_dist(p, road);
        if rd < ROAD_HALF_WIDTH * 2.0 {
            h -= 0.12 * (1.0 - smoothstep(0.0, ROAD_HALF_WIDTH * 2.0, rd));
        }
    }
    h
}

/// Linear-space vertex colour for terrain at a location.
pub fn color_fn(x: f32, z: f32, h: f32, slope: f32) -> [f32; 3] {
    let p = vec2(x, z);
    let n1 = fbm(x * 0.04, z * 0.04, 3, 21);
    let n2 = fbm(x * 0.2, z * 0.2, 2, 22);
    let grass_a = vec3(0.16, 0.36, 0.07);
    let grass_b = vec3(0.30, 0.46, 0.09);
    let grass_dry = vec3(0.46, 0.45, 0.16);
    let forest = vec3(0.12, 0.26, 0.06);
    let dirt = vec3(0.42, 0.30, 0.17);
    let rock = vec3(0.34, 0.32, 0.29);
    let rock_dark = vec3(0.22, 0.21, 0.20);
    let sand = vec3(0.62, 0.55, 0.38);
    let snow = vec3(0.88, 0.9, 0.95);
    let stone_paving = vec3(0.56, 0.53, 0.48);
    let blossom = vec3(0.86, 0.52, 0.62);

    let mut c = grass_a.lerp(grass_b, (n1 * 0.5 + 0.5).clamp(0.0, 1.0));
    c = c.lerp(grass_dry, smoothstep(30.0, 90.0, h) * 0.6);
    let db = p.distance(BAMBOO.pos);
    c = c.lerp(forest, (1.0 - smoothstep(BAMBOO.radius * 0.6, BAMBOO.radius, db)) * 0.8);
    // farm stripes
    let dfa = p.distance(FARMS.pos);
    if dfa < FARMS.radius {
        let stripe = ((h / 1.6).fract() - 0.5).abs() * 2.0;
        c = c.lerp(vec3(0.38, 0.56, 0.12), (1.0 - smoothstep(FARMS.radius * 0.6, FARMS.radius, dfa)) * (1.0 - stripe) * 0.7);
    }
    // blossom petals near lake
    let dl = p.distance(LAKE.pos);
    if dl < LAKE.radius * 1.7 && n2 > 0.25 {
        c = c.lerp(blossom, (1.0 - smoothstep(LAKE.radius, LAKE.radius * 1.7, dl)) * 0.45);
    }
    // roads
    let mut road_w: f32 = 0.0;
    for road in ROADS {
        let (rd, _, _) = polyline_dist(p, road);
        road_w = road_w.max(1.0 - smoothstep(ROAD_HALF_WIDTH * 0.6, ROAD_HALF_WIDTH * 1.4, rd + n2 * 0.8));
    }
    c = c.lerp(dirt, road_w * 0.9);
    // plateaus
    let dv = p.distance(VILLAGE.pos);
    c = c.lerp(dirt * 1.08, (1.0 - smoothstep(VILLAGE.radius * 0.25, VILLAGE.radius * 0.55, dv)) * 0.7);
    let dm = p.distance(MONASTERY.pos);
    c = c.lerp(stone_paving, (1.0 - smoothstep(MONASTERY.radius * 0.55, MONASTERY.radius * 0.8, dm)) * 0.9);
    let dc = p.distance(CAMP.pos);
    c = c.lerp(dirt * 0.8, (1.0 - smoothstep(CAMP.radius * 0.4, CAMP.radius * 0.9, dc)) * 0.75);
    let dfo = p.distance(FORTRESS.pos);
    c = c.lerp(dirt * 0.75, (1.0 - smoothstep(FORTRESS.radius * 0.5, FORTRESS.radius * 1.0, dfo)) * 0.8);
    // stairs
    let (_, t, d) = stair_param(p);
    if t > 0.0 && t < 1.0 && d < STAIR_HALF_WIDTH + 1.5 {
        c = c.lerp(stone_paving, 1.0 - smoothstep(STAIR_HALF_WIDTH, STAIR_HALF_WIDTH + 1.5, d));
    }
    // shores
    c = c.lerp(sand, 1.0 - smoothstep(WATER_Y + 0.2, WATER_Y + 1.3, h));
    // rock on slopes & heights
    let rock_w = smoothstep(0.72, 1.05, slope + n2 * 0.08).max(smoothstep(95.0, 130.0, h + n1 * 15.0));
    c = c.lerp(rock.lerp(rock_dark, (n2 * 0.5 + 0.5).clamp(0.0, 1.0)), rock_w);
    // snow caps
    c = c.lerp(snow, smoothstep(165.0, 200.0, h + n1 * 25.0) * (1.0 - smoothstep(0.9, 1.2, slope)));
    // micro variation
    c *= 0.92 + n2 * 0.1;
    [c.x, c.y, c.z]
}

// ----------------------------------------------------------------------------------------- grid
#[derive(Resource, Clone)]
pub struct Terrain {
    pub n: usize,
    pub h: Vec<f32>,
}

impl Terrain {
    pub fn generate() -> Self {
        let n = (WORLD_HALF * 2.0 / STEP) as usize + 1;
        let mut h = vec![0.0; n * n];
        // parallel by rows using std threads (deterministic)
        let threads = std::thread::available_parallelism().map(|v| v.get()).unwrap_or(4).min(8);
        let rows_per = n.div_ceil(threads);
        std::thread::scope(|s| {
            for (ci, chunk) in h.chunks_mut(rows_per * n).enumerate() {
                s.spawn(move || {
                    for (k, v) in chunk.iter_mut().enumerate() {
                        let idx = ci * rows_per * n + k;
                        let (i, j) = (idx % n, idx / n);
                        let x = -WORLD_HALF + i as f32 * STEP;
                        let z = -WORLD_HALF + j as f32 * STEP;
                        *v = height_fn(x, z);
                    }
                });
            }
        });
        Self { n, h }
    }

    #[inline]
    pub fn at(&self, i: usize, j: usize) -> f32 {
        self.h[j.min(self.n - 1) * self.n + i.min(self.n - 1)]
    }

    /// Height sampled exactly like the rendered triangles (split along the i+j diagonal).
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let fx = ((x + WORLD_HALF) / STEP).clamp(0.0, (self.n - 1) as f32 - 0.001);
        let fz = ((z + WORLD_HALF) / STEP).clamp(0.0, (self.n - 1) as f32 - 0.001);
        let (i, j) = (fx as usize, fz as usize);
        let (u, v) = (fx - i as f32, fz - j as f32);
        let h00 = self.at(i, j);
        let h10 = self.at(i + 1, j);
        let h01 = self.at(i, j + 1);
        let h11 = self.at(i + 1, j + 1);
        if u + v <= 1.0 {
            h00 + (h10 - h00) * u + (h01 - h00) * v
        } else {
            h11 + (h01 - h11) * (1.0 - u) + (h10 - h11) * (1.0 - v)
        }
    }

    pub fn normal(&self, x: f32, z: f32) -> Vec3 {
        let e = STEP;
        let hx = self.height(x + e, z) - self.height(x - e, z);
        let hz = self.height(x, z + e) - self.height(x, z - e);
        vec3(-hx, 2.0 * e, -hz).normalize()
    }

    pub fn slope(&self, x: f32, z: f32) -> f32 {
        let n = self.normal(x, z);
        (1.0 - n.y * n.y).sqrt() / n.y.max(0.05)
    }

    fn grid_normal(&self, i: usize, j: usize) -> Vec3 {
        let l = self.at(i.saturating_sub(1), j);
        let r = self.at(i + 1, j);
        let d = self.at(i, j.saturating_sub(1));
        let u = self.at(i, j + 1);
        vec3(l - r, 2.0 * STEP, d - u).normalize()
    }

    /// Build the mesh for one chunk. `stride` = grid cells per mesh cell (1 = full res).
    pub fn chunk_mesh(&self, ci: usize, cj: usize, stride: usize, skirt: bool) -> Mesh {
        let cells = (CHUNK / STEP) as usize;
        let i0 = ci * cells;
        let j0 = cj * cells;
        let m = cells / stride;
        let mut pos = Vec::with_capacity((m + 1) * (m + 1));
        let mut nor = Vec::with_capacity((m + 1) * (m + 1));
        let mut col = Vec::with_capacity((m + 1) * (m + 1));
        let mut uv = Vec::with_capacity((m + 1) * (m + 1));
        let mut tan: Vec<[f32; 4]> = Vec::with_capacity((m + 1) * (m + 1));
        for b in 0..=m {
            for a in 0..=m {
                let i = i0 + a * stride;
                let j = j0 + b * stride;
                let x = -WORLD_HALF + i as f32 * STEP;
                let z = -WORLD_HALF + j as f32 * STEP;
                let h = self.at(i, j);
                let n = self.grid_normal(i, j);
                let slope = (1.0 - n.y * n.y).sqrt() / n.y.max(0.05);
                let c = color_fn(x, z, h, slope);
                pos.push([x, h, z]);
                nor.push([n.x, n.y, n.z]);
                col.push([c[0], c[1], c[2], 1.0]);
                uv.push([x / 6.0, z / 6.0]);
                // analytic tangent along +u (= +x): (1, dh/dx, 0); bitangent sign -1 => B = -cross(N, T) = +z = +v
                let dhdx = (self.at(i + 1, j) - self.at(i.saturating_sub(1), j)) / (2.0 * STEP);
                let t = vec3(1.0, dhdx, 0.0).normalize();
                tan.push([t.x, t.y, t.z, -1.0]);
            }
        }
        let mut idx: Vec<u32> = Vec::with_capacity(m * m * 6);
        let w = (m + 1) as u32;
        for b in 0..m as u32 {
            for a in 0..m as u32 {
                let i00 = b * w + a;
                let i10 = i00 + 1;
                let i01 = i00 + w;
                let i11 = i01 + 1;
                // diagonal from i10 to i01 (matches Terrain::height)
                idx.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
            }
        }
        if skirt {
            // drop a vertical skirt around the border to hide LOD cracks
            let border: Vec<u32> = (0..w)
                .map(|a| a)
                .chain((1..w).map(|b| b * w + (w - 1)))
                .chain((0..w - 1).rev().map(|a| (w - 1) * w + a))
                .chain((1..w - 1).rev().map(|b| b * w))
                .collect();
            let base = pos.len() as u32;
            for &bi in &border {
                let p = pos[bi as usize];
                pos.push([p[0], p[1] - 3.0, p[2]]);
                nor.push(nor[bi as usize]);
                col.push(col[bi as usize]);
                uv.push(uv[bi as usize]);
                tan.push(tan[bi as usize]);
            }
            let k = border.len() as u32;
            for e in 0..k {
                let a = border[e as usize];
                let b = border[((e + 1) % k) as usize];
                let a2 = base + e;
                let b2 = base + (e + 1) % k;
                idx.extend_from_slice(&[a, b, a2, b, b2, a2]);
                idx.extend_from_slice(&[a, a2, b, b, a2, b2]);
            }
        }
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nor);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tan);
        mesh.insert_indices(Indices::U32(idx));
        mesh
    }

    /// Water surface quads (8 m cells) wherever the terrain dips below the water line.
    pub fn water_mesh(&self) -> Mesh {
        let cell = 4usize; // grid cells per water cell (8 m)
        let cw = (self.n - 1) / cell;
        let mut pos = vec![];
        let mut col = vec![];
        let mut nor = vec![];
        let mut uv = vec![];
        let mut idx: Vec<u32> = vec![];
        for b in 0..cw {
            for a in 0..cw {
                let mut minh = f32::MAX;
                for jj in 0..=cell {
                    for ii in 0..=cell {
                        minh = minh.min(self.at(a * cell + ii, b * cell + jj));
                    }
                }
                if minh > WATER_Y + 0.05 {
                    continue;
                }
                let base = pos.len() as u32;
                for (da, db) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let i = (a + da) * cell;
                    let j = (b + db) * cell;
                    let x = -WORLD_HALF + i as f32 * STEP;
                    let z = -WORLD_HALF + j as f32 * STEP;
                    let depth = (WATER_Y - self.at(i, j)).max(0.0);
                    let shallow = vec3(0.32, 0.62, 0.58);
                    let deep = vec3(0.07, 0.24, 0.32);
                    let c = shallow.lerp(deep, smoothstep(0.0, 1.6, depth));
                    pos.push([x, WATER_Y, z]);
                    nor.push([0.0, 1.0, 0.0]);
                    col.push([c.x, c.y, c.z, 0.55 + 0.35 * smoothstep(0.0, 1.5, depth)]);
                    uv.push([x / 9.0, z / 9.0]);
                }
                idx.extend_from_slice(&[base, base + 2, base + 1, base + 1, base + 2, base + 3]);
            }
        }
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nor);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        mesh.insert_indices(Indices::U32(idx));
        let _ = mesh.generate_tangents();
        mesh
    }

    /// Painted parchment-style world map (RGBA8, `size`x`size`, north up).
    pub fn map_image_rgba(&self, size: usize) -> Vec<u8> {
        let mut out = vec![0u8; size * size * 4];
        let light = vec3(-0.6, 0.8, -0.4).normalize();
        for py in 0..size {
            for px in 0..size {
                let x = -WORLD_HALF + (px as f32 + 0.5) / size as f32 * WORLD_HALF * 2.0;
                let z = -WORLD_HALF + (py as f32 + 0.5) / size as f32 * WORLD_HALF * 2.0;
                let h = self.height(x, z);
                let n = self.normal(x, z);
                let slope = (1.0 - n.y * n.y).sqrt() / n.y.max(0.05);
                let c = color_fn(x, z, h, slope);
                let mut c = vec3(c[0], c[1], c[2]);
                if h < WATER_Y {
                    c = vec3(0.16, 0.36, 0.42);
                }
                let shade = 0.55 + 0.6 * n.dot(light).max(0.0);
                c *= shade;
                // contour lines
                let contour = ((h / 12.0).fract() < 0.08) as i32 as f32;
                c = c.lerp(vec3(0.25, 0.18, 0.1), contour * 0.25 * (h > WATER_Y) as i32 as f32);
                // parchment toning (work in sRGB-ish space)
                let parchment = vec3(0.93, 0.85, 0.66);
                let mut s = vec3(c.x.max(0.0).powf(1.0 / 2.2), c.y.max(0.0).powf(1.0 / 2.2), c.z.max(0.0).powf(1.0 / 2.2));
                s = s.lerp(parchment * s.length() * 0.75, 0.38);
                let vign = {
                    let u = (px as f32 / size as f32 - 0.5) * 2.0;
                    let v = (py as f32 / size as f32 - 0.5) * 2.0;
                    1.0 - 0.35 * smoothstep(0.6, 1.45, (u * u + v * v).sqrt())
                };
                s *= vign;
                let o = (py * size + px) * 4;
                out[o] = (s.x.clamp(0.0, 1.0) * 255.0) as u8;
                out[o + 1] = (s.y.clamp(0.0, 1.0) * 255.0) as u8;
                out[o + 2] = (s.z.clamp(0.0, 1.0) * 255.0) as u8;
                out[o + 3] = 255;
            }
        }
        out
    }
}

pub fn world_to_map(p: Vec2) -> Vec2 {
    (p + Vec2::splat(WORLD_HALF)) / (WORLD_HALF * 2.0)
}
pub fn map_to_world(uv: Vec2) -> Vec2 {
    uv * WORLD_HALF * 2.0 - Vec2::splat(WORLD_HALF)
}

/// Tileable procedural normal map (RGBA8 unorm, tangent space) used for water ripples / ground detail.
pub fn normal_map_image(size: usize, freq: f32, strength: f32, seed: u32) -> Image {
    let mut hgt = vec![0.0f32; size * size];
    for y in 0..size {
        for x in 0..size {
            // tileable via sampling noise on a torus-ish domain (sum of periodic sines + periodic noise)
            let u = x as f32 / size as f32 * std::f32::consts::TAU;
            let v = y as f32 / size as f32 * std::f32::consts::TAU;
            let mut h = 0.0;
            let mut amp = 1.0;
            let mut f = freq;
            for o in 0..4 {
                let s = seed.wrapping_add(o * 31);
                let px = u.cos() * f;
                let py = u.sin() * f;
                let pz = v.cos() * f;
                let pw = v.sin() * f;
                h += amp * (noise(px + pz * 0.7, py + pw * 0.7, s) + noise(pz - py * 0.3, pw + px * 0.3, s + 7)) * 0.5;
                amp *= 0.5;
                f *= 2.0;
            }
            hgt[y * size + x] = h;
        }
    }
    let mut data = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let l = hgt[y * size + (x + size - 1) % size];
            let r = hgt[y * size + (x + 1) % size];
            let d = hgt[((y + size - 1) % size) * size + x];
            let u = hgt[((y + 1) % size) * size + x];
            let n = vec3((l - r) * strength, (d - u) * strength, 1.0).normalize();
            let o = (y * size + x) * 4;
            data[o] = ((n.x * 0.5 + 0.5) * 255.0) as u8;
            data[o + 1] = ((n.y * 0.5 + 0.5) * 255.0) as u8;
            data[o + 2] = ((n.z * 0.5 + 0.5) * 255.0) as u8;
            data[o + 3] = 255;
        }
    }
    let mut img = Image::new(
        Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    img
}

// ----------------------------------------------------------------------------------------- spawning
#[derive(Component)]
pub struct WaterSurface;

#[derive(Resource)]
pub struct TerrainMaterials {
    pub ground: Handle<StandardMaterial>,
    pub water: Handle<StandardMaterial>,
}

pub fn spawn_terrain(
    commands: &mut Commands,
    terrain: &Terrain,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    view_mult: f32,
) -> TerrainMaterials {
    let dbg = std::env::var("BF_DEBUG").unwrap_or_default();
    let detail = images.add(normal_map_image(256, 3.0, 1.1, 5));
    let ground = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.93,
        reflectance: 0.2,
        normal_map_texture: if dbg.contains("terrain_nonormal") { None } else { Some(detail) },
        unlit: dbg.contains("terrain_unlit"),
        ..default()
    });
    let lod0_only = dbg.contains("terrain_lod0only");
    let ripples = images.add(normal_map_image(256, 2.0, 3.0, 9));
    let water = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, 1.0),
        perceptual_roughness: 0.06,
        reflectance: 0.8,
        alpha_mode: AlphaMode::Blend,
        normal_map_texture: Some(ripples),
        specular_transmission: 0.0,
        ..default()
    });

    let chunks = (WORLD_HALF * 2.0 / CHUNK) as usize;
    let lod0_end = if lod0_only { 100000.0 } else { 150.0 * view_mult };
    for cj in 0..chunks {
        for ci in 0..chunks {
            let m0 = meshes.add(terrain.chunk_mesh(ci, cj, 1, false));
            let m1 = meshes.add(terrain.chunk_mesh(ci, cj, 4, true));
            let parent = commands
                .spawn((Name::new(format!("terrain_{ci}_{cj}")), Transform::default(), Visibility::default(), TerrainChunk))
                .id();
            commands.spawn((
                Mesh3d(m0),
                MeshMaterial3d(ground.clone()),
                Transform::default(),
                // Abrupt (non-dithered) switch, decided per chunk on the CPU: dithered cross-fades are evaluated
                // per pixel and leave holes on 64 m chunks whose centre and far edge fall on different sides.
                VisibilityRange { start_margin: 0.0..0.0, end_margin: lod0_end..lod0_end, use_aabb: true },
                ChildOf(parent),
            ));
            commands.spawn((
                Mesh3d(m1),
                MeshMaterial3d(ground.clone()),
                Transform::default(),
                VisibilityRange { start_margin: lod0_end..lod0_end, end_margin: 100000.0..100000.0, use_aabb: true },
                ChildOf(parent),
            ));
        }
    }
    let wm = meshes.add(terrain.water_mesh());
    commands.spawn((
        Name::new("water"),
        Mesh3d(wm),
        MeshMaterial3d(water.clone()),
        Transform::default(),
        WaterSurface,
        bevy::pbr::NotShadowCaster,
    ));
    TerrainMaterials { ground, water }
}

#[derive(Component)]
pub struct TerrainChunk;

/// Scroll water ripples.
pub fn animate_water(time: Res<Time>, tm: Option<Res<TerrainMaterials>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let Some(tm) = tm else { return };
    if let Some(m) = mats.get_mut(&tm.water) {
        let t = time.elapsed_secs();
        m.uv_transform = bevy::math::Affine2::from_translation(vec2(t * 0.013, t * 0.021));
    }
}

/// Distance to the nearest road polyline.
pub fn polyline_dist_any_road(p: Vec2) -> f32 {
    ROADS.iter().map(|r| polyline_dist(p, r).0).fold(f32::MAX, f32::min)
}
