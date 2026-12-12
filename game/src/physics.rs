//! Lightweight kinematic collision: terrain heightfield + oriented boxes, cylinders, arch bridges and decks
//! from the Blender collider export, in a uniform spatial hash.

use crate::terrain::Terrain;
use bevy::math::{vec2, vec3, Vec2, Vec3};
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ColliderDef {
    Box {
        c: [f32; 3],
        h: [f32; 3],
        #[serde(default)]
        walkable: bool,
    },
    Cyl {
        c: [f32; 3],
        r: f32,
        h: f32,
    },
    Arch {
        half_len: f32,
        half_w: f32,
        height: f32,
        base: f32,
    },
    Deck {
        half_len: f32,
        half_w: f32,
        z: f32,
    },
}

/// Blender (x, y, z-up) -> Bevy (x, z-up -> y, -y -> z).
#[inline]
pub fn b2b(v: [f32; 3]) -> Vec3 {
    vec3(v[0], v[2], -v[1])
}

#[derive(Clone, Debug)]
pub enum Shape {
    /// Oriented box: centre, half extents (local), yaw.
    Box { c: Vec3, h: Vec3, yaw: f32, walkable: bool },
    Cyl { c: Vec3, r: f32, h: f32 },
    /// Arched deck: base point, yaw, half length (local X), half width (local Z), crown height & base height.
    Arch { o: Vec3, yaw: f32, half_len: f32, half_w: f32, height: f32, base: f32 },
    Deck { o: Vec3, yaw: f32, half_len: f32, half_w: f32, z: f32 },
}

impl Shape {
    fn bounds(&self) -> (Vec2, Vec2) {
        match self {
            Shape::Box { c, h, .. } => {
                let r = vec2(h.x, h.z).length();
                (vec2(c.x - r, c.z - r), vec2(c.x + r, c.z + r))
            }
            Shape::Cyl { c, r, .. } => (vec2(c.x - r, c.z - r), vec2(c.x + r, c.z + r)),
            Shape::Arch { o, half_len, half_w, .. } | Shape::Deck { o, half_len, half_w, .. } => {
                let r = vec2(*half_len, *half_w).length();
                (vec2(o.x - r, o.z - r), vec2(o.x + r, o.z + r))
            }
        }
    }
}

#[inline]
fn to_local(p: Vec3, o: Vec3, yaw: f32) -> Vec3 {
    let d = p - o;
    let (s, c) = yaw.sin_cos();
    // inverse of rotation about Y by yaw
    vec3(c * d.x - s * d.z, d.y, s * d.x + c * d.z)
}

#[inline]
fn from_local_dir(d: Vec2, yaw: f32) -> Vec2 {
    let (s, c) = yaw.sin_cos();
    vec2(c * d.x + s * d.y, -s * d.x + c * d.y)
}

#[derive(Resource, Default)]
pub struct CollisionWorld {
    pub shapes: Vec<Shape>,
    grid: HashMap<(i32, i32), Vec<u32>>,
}

const CELL: f32 = 16.0;

impl CollisionWorld {
    pub fn clear(&mut self) {
        self.shapes.clear();
        self.grid.clear();
    }

    pub fn add(&mut self, s: Shape) {
        let id = self.shapes.len() as u32;
        let (lo, hi) = s.bounds();
        let (x0, z0) = ((lo.x / CELL).floor() as i32, (lo.y / CELL).floor() as i32);
        let (x1, z1) = ((hi.x / CELL).floor() as i32, (hi.y / CELL).floor() as i32);
        for gx in x0..=x1 {
            for gz in z0..=z1 {
                self.grid.entry((gx, gz)).or_default().push(id);
            }
        }
        self.shapes.push(s);
    }

    /// Add all colliders of a placed asset.
    pub fn add_instance(&mut self, defs: &[ColliderDef], pos: Vec3, yaw: f32, scale: f32) {
        let rot = Quat::from_rotation_y(yaw);
        for d in defs {
            match d {
                ColliderDef::Box { c, h, walkable } => {
                    let lc = b2b(*c) * scale;
                    let hh = vec3(h[0], h[2], h[1]) * scale;
                    self.add(Shape::Box { c: pos + rot * lc, h: hh, yaw, walkable: *walkable });
                }
                ColliderDef::Cyl { c, r, h } => {
                    let lc = b2b(*c) * scale;
                    self.add(Shape::Cyl { c: pos + rot * lc, r: r * scale, h: h * scale });
                }
                ColliderDef::Arch { half_len, half_w, height, base } => {
                    self.add(Shape::Arch { o: pos, yaw, half_len: half_len * scale, half_w: half_w * scale, height: height * scale, base: base * scale });
                }
                ColliderDef::Deck { half_len, half_w, z } => {
                    self.add(Shape::Deck { o: pos, yaw, half_len: half_len * scale, half_w: half_w * scale, z: z * scale });
                }
            }
        }
    }

    fn nearby(&self, p: Vec2, r: f32) -> impl Iterator<Item = &Shape> + '_ {
        let (x0, z0) = (((p.x - r) / CELL).floor() as i32, ((p.y - r) / CELL).floor() as i32);
        let (x1, z1) = (((p.x + r) / CELL).floor() as i32, ((p.y + r) / CELL).floor() as i32);
        let mut ids: Vec<u32> = Vec::new();
        for gx in x0..=x1 {
            for gz in z0..=z1 {
                if let Some(v) = self.grid.get(&(gx, gz)) {
                    ids.extend_from_slice(v);
                }
            }
        }
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter().map(move |i| &self.shapes[i as usize])
    }

    /// Highest walkable surface at (x,z) that is not above `feet + step`. Returns (height, on_structure).
    pub fn ground(&self, terrain: &Terrain, p: Vec3, step: f32) -> (f32, bool) {
        let mut g = terrain.height(p.x, p.z);
        let mut on = false;
        for s in self.nearby(vec2(p.x, p.z), 1.0) {
            let top = match s {
                Shape::Box { c, h, yaw, .. } => {
                    let l = to_local(p, *c, *yaw);
                    if l.x.abs() <= h.x && l.z.abs() <= h.z {
                        Some(c.y + h.y)
                    } else {
                        None
                    }
                }
                Shape::Cyl { c, r, h } => {
                    if vec2(p.x - c.x, p.z - c.z).length() <= *r {
                        Some(c.y + h)
                    } else {
                        None
                    }
                }
                Shape::Arch { o, yaw, half_len, half_w, height, base } => {
                    let l = to_local(p, *o, *yaw);
                    if l.x.abs() <= *half_len && l.z.abs() <= *half_w {
                        let u = l.x / half_len;
                        Some(o.y + (height - base) * (1.0 - u * u) + base)
                    } else {
                        None
                    }
                }
                Shape::Deck { o, yaw, half_len, half_w, z } => {
                    let l = to_local(p, *o, *yaw);
                    if l.x.abs() <= *half_len && l.z.abs() <= *half_w {
                        Some(o.y + z)
                    } else {
                        None
                    }
                }
            };
            if let Some(t) = top {
                if t <= p.y + step && t > g {
                    g = t;
                    on = true;
                }
            }
        }
        (g, on)
    }

    /// Push a vertical capsule (feet at p, radius r, height ht) out of solid shapes. Returns true if blocked.
    pub fn resolve(&self, p: &mut Vec3, r: f32, ht: f32, step: f32) -> bool {
        let mut hit = false;
        for _ in 0..2 {
            let shapes: Vec<&Shape> = self.nearby(vec2(p.x, p.z), r + 1.0).collect();
            for s in shapes {
                match s {
                    Shape::Box { c, h, yaw, .. } => {
                        let top = c.y + h.y;
                        let bot = c.y - h.y;
                        if p.y + step >= top || p.y + ht <= bot {
                            continue;
                        }
                        let l = to_local(*p, *c, *yaw);
                        let q = vec2(l.x.clamp(-h.x, h.x), l.z.clamp(-h.z, h.z));
                        let d = vec2(l.x, l.z) - q;
                        let dist = d.length();
                        if dist < r {
                            let push = if dist > 1e-4 {
                                d / dist * (r - dist)
                            } else {
                                // inside: push out along the shallowest axis
                                let px = h.x - l.x.abs();
                                let pz = h.z - l.z.abs();
                                if px < pz {
                                    vec2((px + r) * l.x.signum(), 0.0)
                                } else {
                                    vec2(0.0, (pz + r) * l.z.signum())
                                }
                            };
                            let w = from_local_dir(push, *yaw);
                            p.x += w.x;
                            p.z += w.y;
                            hit = true;
                        }
                    }
                    Shape::Cyl { c, r: cr, h } => {
                        let top = c.y + h;
                        let bot = c.y - h;
                        if p.y + step >= top || p.y + ht <= bot {
                            continue;
                        }
                        let d = vec2(p.x - c.x, p.z - c.z);
                        let dist = d.length();
                        let min = r + cr;
                        if dist < min {
                            let n = if dist > 1e-4 { d / dist } else { vec2(1.0, 0.0) };
                            p.x = c.x + n.x * min;
                            p.z = c.z + n.y * min;
                            hit = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        hit
    }

    /// Segment test against solid boxes/cylinders (for camera occlusion & line of sight). Returns hit fraction.
    pub fn segment_hit(&self, a: Vec3, b: Vec3) -> Option<f32> {
        let mid = (a + b) * 0.5;
        let half = (b - a).length() * 0.5;
        let mut best: Option<f32> = None;
        let steps = ((b - a).length() / 0.4).ceil().max(2.0) as usize;
        let shapes: Vec<&Shape> = self.nearby(vec2(mid.x, mid.z), half + 2.0).collect();
        if shapes.is_empty() {
            return None;
        }
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let p = a.lerp(b, t);
            for s in &shapes {
                let inside = match s {
                    Shape::Box { c, h, yaw, .. } => {
                        let l = to_local(p, *c, *yaw);
                        l.x.abs() < h.x && l.z.abs() < h.z && (p.y - c.y).abs() < h.y
                    }
                    Shape::Cyl { c, r, h } => vec2(p.x - c.x, p.z - c.z).length() < *r && (p.y - c.y).abs() < *h,
                    _ => false,
                };
                if inside {
                    best = Some(best.map_or(t, |bb: f32| bb.min(t)));
                }
            }
            if best.is_some() {
                break;
            }
        }
        best
    }
}

/// Kinematic body for characters.
#[derive(Component, Debug)]
pub struct Body {
    pub vel: Vec3,
    pub radius: f32,
    pub height: f32,
    pub grounded: bool,
    pub ground_y: f32,
    pub gravity: f32,
    pub water_depth: f32,
    pub on_structure: bool,
    pub mass: f32,
    /// Horizontal velocity that is not damped by input (knockback / root motion), decays over time.
    pub impulse: Vec3,
    pub fall_start: f32,
}

impl Body {
    pub fn new(radius: f32, height: f32, mass: f32) -> Self {
        Self {
            vel: Vec3::ZERO,
            radius,
            height,
            grounded: true,
            ground_y: 0.0,
            gravity: 1.0,
            water_depth: 0.0,
            on_structure: false,
            mass,
            impulse: Vec3::ZERO,
            fall_start: 0.0,
        }
    }
}

pub const GRAVITY: f32 = 26.0;
pub const STEP_UP: f32 = 0.55;
pub const MAX_CLIMB_SLOPE: f32 = 1.25; // rise/run

/// Integrate all bodies: horizontal move with slope + solid collision, gravity, grounding, body-body separation.
pub fn integrate_bodies(
    time: Res<Time>,
    terrain: Option<Res<Terrain>>,
    world: Res<CollisionWorld>,
    mut q: Query<(Entity, &mut Transform, &mut Body)>,
) {
    let Some(terrain) = terrain else { return };
    let dt = time.delta_secs().min(0.05);
    if dt <= 0.0 {
        return;
    }
    for (_, mut tf, mut b) in q.iter_mut() {
        let mut p = tf.translation;
        let horiz = vec3(b.vel.x + b.impulse.x, 0.0, b.vel.z + b.impulse.z) * dt;
        // decay impulse
        let decay = (-6.0 * dt).exp();
        b.impulse *= decay;
        if b.impulse.length_squared() < 0.01 {
            b.impulse = Vec3::ZERO;
        }
        let old = p;
        let mut np = p + horiz;
        // slope limit (only for terrain, structures handled by step)
        if b.grounded && horiz.length_squared() > 1e-8 {
            let (g_new, _) = world.ground(&terrain, vec3(np.x, p.y, np.z), STEP_UP);
            let rise = g_new - b.ground_y;
            let run = horiz.length();
            if rise > STEP_UP && rise / run.max(1e-3) > MAX_CLIMB_SLOPE {
                // try sliding along the contour
                let n = terrain.normal(np.x, np.z);
                let along = vec3(horiz.x, 0.0, horiz.z) - vec3(n.x, 0.0, n.z).normalize_or_zero() * vec3(horiz.x, 0.0, horiz.z).dot(vec3(n.x, 0.0, n.z).normalize_or_zero()).min(0.0);
                np = p + along * 0.5;
                let (g2, _) = world.ground(&terrain, vec3(np.x, p.y, np.z), STEP_UP);
                if g2 - b.ground_y > STEP_UP {
                    np = p;
                }
            }
        }
        p.x = np.x;
        p.z = np.z;
        world.resolve(&mut p, b.radius, b.height, STEP_UP);
        // world limit
        let r = vec2(p.x, p.z).length();
        if r > 560.0 {
            let k = 560.0 / r;
            p.x *= k;
            p.z *= k;
        }
        // vertical
        let (g, on) = world.ground(&terrain, p, STEP_UP.max(if b.grounded { STEP_UP } else { 0.05 }));
        b.on_structure = on;
        if b.grounded {
            if g > p.y - 0.6 && b.vel.y <= 0.0 {
                p.y = g;
                b.vel.y = 0.0;
            } else {
                b.grounded = false;
                b.fall_start = p.y;
            }
        } else {
            b.vel.y -= GRAVITY * b.gravity * dt;
            p.y += b.vel.y * dt;
            if p.y <= g && b.vel.y <= 0.0 {
                p.y = g;
                b.vel.y = 0.0;
                b.grounded = true;
            }
        }
        b.ground_y = g;
        b.water_depth = (crate::layout::WATER_Y - g).max(0.0);
        if !p.is_finite() {
            p = old;
        }
        tf.translation = p;
    }

    // soft body-body separation
    let mut items: Vec<(Entity, Vec3, f32, f32)> = q.iter().map(|(e, t, b)| (e, t.translation, b.radius, b.mass)).collect();
    let n = items.len();
    let mut pushes = vec![Vec3::ZERO; n];
    for i in 0..n {
        for j in (i + 1)..n {
            let d = vec2(items[j].1.x - items[i].1.x, items[j].1.z - items[i].1.z);
            if (items[j].1.y - items[i].1.y).abs() > 1.6 {
                continue;
            }
            let min = items[i].2 + items[j].2;
            let dist = d.length();
            if dist < min && dist > 1e-4 {
                let overlap = min - dist;
                let n2 = d / dist;
                let wi = items[j].3 / (items[i].3 + items[j].3);
                let wj = 1.0 - wi;
                pushes[i] -= vec3(n2.x, 0.0, n2.y) * overlap * wi;
                pushes[j] += vec3(n2.x, 0.0, n2.y) * overlap * wj;
            }
        }
    }
    for (k, item) in items.iter_mut().enumerate() {
        if pushes[k] != Vec3::ZERO {
            if let Ok((_, mut tf, _)) = q.get_mut(item.0) {
                let mut p = tf.translation + pushes[k];
                world.resolve(&mut p, item.2, 1.5, STEP_UP);
                tf.translation.x = p.x;
                tf.translation.z = p.z;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_pushes_out_and_supports() {
        let mut w = CollisionWorld::default();
        w.add(Shape::Box { c: vec3(0.0, 1.0, 0.0), h: vec3(2.0, 1.0, 2.0), yaw: 0.3, walkable: true });
        let mut p = vec3(0.5, 0.0, 0.2);
        assert!(w.resolve(&mut p, 0.4, 1.6, 0.5));
        let l = to_local(p, vec3(0.0, 1.0, 0.0), 0.3);
        assert!(l.x.abs() >= 2.0 + 0.39 || l.z.abs() >= 2.0 + 0.39, "{l:?}");
        // standing on top is allowed and reports the box top as ground
        let t = Terrain { n: 3, h: vec![0.0; 9] };
        let (g, on) = w.ground(&t, vec3(0.0, 2.1, 0.0), 0.5);
        assert!(on);
        assert!((g - 2.0).abs() < 1e-4);
    }

    #[test]
    fn arch_profile_peaks_in_middle() {
        let mut w = CollisionWorld::default();
        w.add(Shape::Arch { o: Vec3::ZERO, yaw: 0.0, half_len: 14.0, half_w: 2.0, height: 3.0, base: 0.4 });
        let t = Terrain { n: 3, h: vec![-5.0; 9] };
        let (mid, _) = w.ground(&t, vec3(0.0, 10.0, 0.0), 0.5);
        let (end, _) = w.ground(&t, vec3(13.9, 10.0, 0.0), 0.5);
        assert!((mid - 3.0).abs() < 1e-3);
        assert!(end < 0.6);
    }

    #[test]
    fn collider_json_parses() {
        let s = r#"[{"type":"box","c":[0,0,1],"h":[1,2,1],"walkable":true},{"type":"cyl","c":[0,0,1],"r":0.5,"h":1},
                    {"type":"arch","half_len":14,"half_w":2,"height":3,"base":0.4},{"type":"deck","half_len":10,"half_w":1.3,"z":0.06}]"#;
        let v: Vec<ColliderDef> = serde_json::from_str(s).unwrap();
        assert_eq!(v.len(), 4);
    }
}
