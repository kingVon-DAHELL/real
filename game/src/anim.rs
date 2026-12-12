//! Character animation runtime: per-character Animator driving Bevy's AnimationPlayer with cross-fades,
//! clip events (hits, footsteps, VFX cues) from the Blender clip metadata, LOD hookup, head look-at and
//! two-bone foot IK on uneven ground.

use crate::assets::{ClipEvent, Libraries};
use crate::physics::CollisionWorld;
use crate::terrain::Terrain;
use bevy::prelude::*;
use bevy::render::view::VisibilityRange;
use bevy::scene::SceneInstanceReady;
use std::collections::HashMap;
use std::time::Duration;

/// Marker on the child entity that carries the SceneRoot of a character model.
#[derive(Component)]
pub struct ModelOf(pub Entity);

#[derive(Component)]
pub struct Rig {
    pub player: Entity,
    pub bones: HashMap<String, Entity>,
}

#[derive(Clone, Debug)]
pub struct FiredEvent {
    pub kind: String,
    pub bone: Option<String>,
    pub clip: String,
}

#[derive(Component)]
pub struct Animator {
    pub key: String,
    pub current: String,
    requested: Option<(String, f32, bool)>,
    pub time: f32,
    pub duration: f32,
    pub looping: bool,
    pub speed: f32,
    applied_speed: f32,
    pub finished: bool,
    pub fired: Vec<FiredEvent>,
    events: Vec<ClipEvent>,
    pub ready: bool,
}

impl Animator {
    pub fn new(key: &str) -> Self {
        Self {
            key: key.to_string(),
            current: String::new(),
            requested: Some(("idle".into(), 0.0, true)),
            time: 0.0,
            duration: 1.0,
            looping: true,
            speed: 1.0,
            applied_speed: 1.0,
            finished: false,
            fired: vec![],
            events: vec![],
            ready: false,
        }
    }
    /// Cross-fade to a clip if it is not already playing.
    pub fn play(&mut self, clip: &str, blend: f32) {
        if self.current == clip && self.requested.is_none() {
            return;
        }
        if let Some((r, _, _)) = &self.requested {
            if r == clip {
                return;
            }
        }
        self.requested = Some((clip.to_string(), blend, false));
    }
    /// Restart a clip from the beginning even if it is playing.
    pub fn restart(&mut self, clip: &str, blend: f32) {
        self.requested = Some((clip.to_string(), blend, true));
    }
    pub fn is(&self, clip: &str) -> bool {
        self.current == clip && self.requested.is_none()
    }
    pub fn progress(&self) -> f32 {
        (self.time / self.duration.max(1e-3)).clamp(0.0, 1.0)
    }
    pub fn pending(&self) -> bool {
        self.requested.is_some()
    }
    pub fn event_time(&self, kind: &str) -> Option<f32> {
        self.events.iter().find(|e| e.kind == kind).map(|e| e.t)
    }
}

/// Head / neck look-at target (world space).
#[derive(Component, Default)]
pub struct LookAt {
    pub target: Option<Vec3>,
    pub weight: f32,
}

/// Enables foot IK for this character.
#[derive(Component)]
pub struct FootIk {
    pub pelvis_offset: f32,
}

/// Spawn the visual model of a character as a child of `owner`.
pub fn spawn_model(commands: &mut Commands, libs: &Libraries, owner: Entity, key: &str, scale: f32) -> Entity {
    let lib = libs.char(key);
    let model = commands
        .spawn((
            SceneRoot(lib.scene.clone()),
            Transform::from_scale(Vec3::splat(scale)),
            ModelOf(owner),
            ChildOf(owner),
        ))
        .observe(on_model_ready)
        .id();
    model
}

fn on_model_ready(
    trigger: Trigger<SceneInstanceReady>,
    mut commands: Commands,
    models: Query<&ModelOf>,
    children: Query<&Children>,
    names: Query<&Name>,
    players: Query<(), With<AnimationPlayer>>,
    meshes: Query<(), With<Mesh3d>>,
    animators: Query<&Animator>,
    libs: Res<Libraries>,
) {
    let model = trigger.target();
    let Ok(owner) = models.get(model).map(|m| m.0) else { return };
    let mut player = None;
    let mut bones = HashMap::new();
    let mut stack = vec![model];
    while let Some(e) = stack.pop() {
        if players.get(e).is_ok() && player.is_none() {
            player = Some(e);
        }
        if let Ok(n) = names.get(e) {
            let s = n.as_str();
            bones.insert(s.to_string(), e);
            // LOD: body LOD1 swaps in at a distance
            if s.ends_with("_LOD1") {
                commands.entity(e).insert(VisibilityRange { start_margin: 24.0..24.0, end_margin: 150.0..150.0, use_aabb: false });
            } else if s.ends_with("_Body") {
                commands.entity(e).insert(VisibilityRange { start_margin: 0.0..0.0, end_margin: 24.0..24.0, use_aabb: false });
            }
        }
        if let Ok(ch) = children.get(e) {
            stack.extend(ch.iter());
        }
    }
    // mesh primitives are children of named mesh nodes: propagate the LOD range to them
    for (name, &e) in bones.clone().iter() {
        let range = if name.ends_with("_LOD1") {
            Some(VisibilityRange { start_margin: 24.0..24.0, end_margin: 150.0..150.0, use_aabb: false })
        } else if name.ends_with("_Body") {
            Some(VisibilityRange { start_margin: 0.0..0.0, end_margin: 24.0..24.0, use_aabb: false })
        } else if !name.contains("_Rig") && !name.contains('.') && meshes.get(e).is_err() {
            // other mesh nodes (eyes, props) hide beyond 150 m
            None
        } else {
            None
        };
        if let (Some(r), Ok(ch)) = (range, children.get(e)) {
            for c in ch.iter() {
                if meshes.get(c).is_ok() {
                    commands.entity(c).insert(r.clone());
                }
            }
        }
    }
    let Some(player) = player else {
        warn!("no AnimationPlayer in model of {owner:?}");
        return;
    };
    let key = animators.get(owner).map(|a| a.key.clone()).unwrap_or_default();
    if let Some(lib) = libs.chars.get(&key) {
        commands.entity(player).insert((AnimationGraphHandle(lib.graph.clone()), AnimationTransitions::new()));
    }
    commands.entity(owner).insert(Rig { player, bones });
}

/// Apply requested clips, advance our own clip clock and emit events.
pub fn drive_animators(
    time: Res<Time>,
    libs: Res<Libraries>,
    mut q: Query<(&mut Animator, Option<&Rig>)>,
    mut players: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
) {
    let dt = time.delta_secs();
    for (mut an, rig) in q.iter_mut() {
        an.fired.clear();
        let Some(rig) = rig else { continue };
        let Ok((mut player, mut transitions)) = players.get_mut(rig.player) else { continue };
        let Some(lib) = libs.chars.get(&an.key) else { continue };
        an.ready = true;
        if let Some((clip, blend, restart)) = an.requested.take() {
            let clip = if lib.nodes.contains_key(&clip) { clip } else { "idle".to_string() };
            if clip != an.current || restart || an.current.is_empty() {
                if let Some(&node) = lib.nodes.get(&clip) {
                    let meta = lib.meta.get(&clip);
                    let looping = meta.map(|m| m.looping).unwrap_or(true);
                    let speed = an.speed;
                    let active = transitions.play(&mut player, node, Duration::from_secs_f32(blend.max(0.001)));
                    active.set_speed(speed);
                    if looping {
                        active.repeat();
                    }
                    if restart {
                        active.replay();
                        active.set_speed(speed);
                    }
                    an.applied_speed = speed;
                    an.current = clip.clone();
                    an.time = 0.0;
                    an.duration = meta.map(|m| m.seconds).unwrap_or(1.0);
                    an.looping = looping;
                    an.finished = false;
                    an.events = meta.map(|m| m.events.clone()).unwrap_or_default();
                }
            }
        }
        if (an.applied_speed - an.speed).abs() > 1e-4 {
            if let Some(&node) = lib.nodes.get(&an.current) {
                if let Some(a) = player.animation_mut(node) {
                    a.set_speed(an.speed);
                }
            }
            an.applied_speed = an.speed;
        }
        let prev = an.time;
        let mut now = prev + dt * an.speed;
        let dur = an.duration.max(1e-3);
        let mut wrapped = false;
        if an.looping {
            if now >= dur {
                now -= dur;
                wrapped = true;
            }
        } else if now >= dur {
            now = dur;
            an.finished = true;
        }
        let current = an.current.clone();
        let mut fired = vec![];
        for e in &an.events {
            let hit = if wrapped { e.t > prev || e.t <= now } else { e.t > prev && e.t <= now };
            if hit || (prev == 0.0 && e.t == 0.0 && now > 0.0) {
                fired.push(FiredEvent { kind: e.kind.clone(), bone: e.bone.clone(), clip: current.clone() });
            }
        }
        an.fired = fired;
        an.time = now;
    }
}

/// World transform of an entity computed by walking up the hierarchy from current local Transforms
/// (correct even before transform propagation runs this frame).
pub fn world_of(e: Entity, tfs: &Query<(&mut Transform, Option<&ChildOf>)>) -> Transform {
    let mut chain = vec![];
    let mut cur = Some(e);
    while let Some(c) = cur {
        match tfs.get(c) {
            Ok((t, p)) => {
                chain.push(*t);
                cur = p.map(|p| p.parent());
            }
            Err(_) => break,
        }
    }
    let mut acc = Transform::IDENTITY;
    for t in chain.iter().rev() {
        acc = acc.mul_transform(*t);
    }
    acc
}

/// Post-animation procedural layer: head look-at and foot IK. Runs after Bevy's animation system and before
/// transform propagation.
pub fn procedural_layer(
    time: Res<Time>,
    terrain: Option<Res<Terrain>>,
    world: Res<CollisionWorld>,
    mut chars: Query<(Entity, &Rig, Option<&mut LookAt>, Option<&mut FootIk>, &crate::physics::Body)>,
    mut tfs: Query<(&mut Transform, Option<&ChildOf>)>,
) {
    let Some(terrain) = terrain else { return };
    let dt = time.delta_secs();
    for (_e, rig, look, ik, body) in chars.iter_mut() {
        // --- head look-at
        if let Some(mut look) = look {
            let goal = if look.target.is_some() { 1.0 } else { 0.0 };
            look.weight += (goal - look.weight) * (1.0 - (-6.0 * dt).exp());
            if let (Some(target), Some(&head), Some(&neck)) = (look.target, rig.bones.get("head"), rig.bones.get("neck")) {
                if look.weight > 0.01 {
                    for (bone, share) in [(neck, 0.4f32), (head, 0.6f32)] {
                        let w = world_of(bone, &tfs);
                        let parent = tfs.get(bone).ok().and_then(|(_, p)| p.map(|p| p.parent()));
                        let Some(parent) = parent else { continue };
                        let pw = world_of(parent, &tfs);
                        // character facing from bone forward: bones roll so local Z points forward-ish; use world dir
                        let to = (target - w.translation).normalize_or_zero();
                        if to == Vec3::ZERO {
                            continue;
                        }
                        let fwd = (w.rotation * Vec3::Z).normalize_or_zero();
                        let fwd_flat = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
                        let to_flat = Vec3::new(to.x, 0.0, to.z).normalize_or_zero();
                        if fwd_flat == Vec3::ZERO || to_flat == Vec3::ZERO {
                            continue;
                        }
                        let mut yaw = fwd_flat.x.atan2(fwd_flat.z);
                        let tyaw = to_flat.x.atan2(to_flat.z);
                        let mut dy = tyaw - yaw;
                        while dy > std::f32::consts::PI {
                            dy -= std::f32::consts::TAU;
                        }
                        while dy < -std::f32::consts::PI {
                            dy += std::f32::consts::TAU;
                        }
                        let dy = dy.clamp(-1.1, 1.1) * share * look.weight;
                        let pitch = (to.y.asin() - fwd.y.asin()).clamp(-0.45, 0.45) * share * look.weight;
                        yaw += dy;
                        let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
                        let r_world = Quat::from_rotation_y(dy) * Quat::from_axis_angle(right, -pitch);
                        // local' = P^-1 * R * P * local
                        if let Ok((mut t, _)) = tfs.get_mut(bone) {
                            let local = t.rotation;
                            t.rotation = (pw.rotation.inverse() * r_world * pw.rotation * local).normalize();
                        }
                    }
                }
            }
        }
        // --- foot IK (only when standing on terrain and grounded)
        if let Some(mut ik) = ik {
            if !body.grounded {
                ik.pelvis_offset *= 0.8;
                continue;
            }
            let (Some(&hips), Some(&tl), Some(&sl), Some(&fl), Some(&tr), Some(&sr), Some(&fr)) = (
                rig.bones.get("hips"),
                rig.bones.get("thigh.L"),
                rig.bones.get("shin.L"),
                rig.bones.get("foot.L"),
                rig.bones.get("thigh.R"),
                rig.bones.get("shin.R"),
                rig.bones.get("foot.R"),
            ) else {
                continue;
            };
            let root_ground = body.ground_y;
            let mut offs = [0.0f32; 2];
            let legs = [(tl, sl, fl), (tr, sr, fr)];
            for (k, (_, _, foot)) in legs.iter().enumerate() {
                let fw = world_of(*foot, &tfs).translation;
                let g = world.ground(&terrain, Vec3::new(fw.x, root_ground + 0.6, fw.z), 0.6).0;
                offs[k] = (g - root_ground).clamp(-0.35, 0.3);
            }
            let pelvis_target = offs[0].min(offs[1]).min(0.0);
            ik.pelvis_offset += (pelvis_target - ik.pelvis_offset) * (1.0 - (-12.0 * dt).exp());
            if ik.pelvis_offset.abs() < 0.003 && offs[0].abs() < 0.01 && offs[1].abs() < 0.01 {
                continue;
            }
            // lower the hips in world space
            let hips_parent = tfs.get(hips).ok().and_then(|(_, p)| p.map(|p| p.parent()));
            if let Some(hp) = hips_parent {
                let pw = world_of(hp, &tfs);
                let local_delta = pw.rotation.inverse() * Vec3::new(0.0, ik.pelvis_offset, 0.0) / pw.scale.y.max(1e-4);
                if let Ok((mut t, _)) = tfs.get_mut(hips) {
                    t.translation += local_delta;
                }
            }
            for (k, (thigh, shin, foot)) in legs.iter().enumerate() {
                let a = world_of(*thigh, &tfs);
                let b = world_of(*shin, &tfs);
                let c = world_of(*foot, &tfs);
                let target = c.translation + Vec3::new(0.0, offs[k], 0.0);
                two_bone_ik(*thigh, *shin, a.translation, b.translation, c.translation, target, &mut tfs);
            }
        }
    }
}

/// Analytic two-bone IK in world space; writes back local rotations of the two joints.
fn two_bone_ik(
    upper: Entity,
    lower: Entity,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    target: Vec3,
    tfs: &mut Query<(&mut Transform, Option<&ChildOf>)>,
) {
    let lab = (b - a).length();
    let lcb = (c - b).length();
    if lab < 1e-4 || lcb < 1e-4 {
        return;
    }
    let lat = (target - a).length().clamp(0.01, (lab + lcb) * 0.999);
    let ac = c - a;
    let ab = b - a;
    let at = target - a;
    let ac_ab_0 = (ac.normalize().dot(ab.normalize())).clamp(-1.0, 1.0).acos();
    let ba_bc_0 = ((a - b).normalize().dot((c - b).normalize())).clamp(-1.0, 1.0).acos();
    let ac_at_0 = (ac.normalize().dot(at.normalize())).clamp(-1.0, 1.0).acos();
    let ac_ab_1 = ((lcb * lcb - lab * lab - lat * lat) / (-2.0 * lab * lat)).clamp(-1.0, 1.0).acos();
    let ba_bc_1 = ((lat * lat - lab * lab - lcb * lcb) / (-2.0 * lab * lcb)).clamp(-1.0, 1.0).acos();
    let axis0 = ac.cross(ab).normalize_or_zero();
    let axis1 = ac.cross(at).normalize_or_zero();
    if axis0 == Vec3::ZERO {
        return;
    }
    let r0 = Quat::from_axis_angle(axis0, ac_ab_1 - ac_ab_0);
    let r1 = Quat::from_axis_angle(axis0, ba_bc_1 - ba_bc_0);
    let r2 = if axis1 != Vec3::ZERO { Quat::from_axis_angle(axis1, ac_at_0) } else { Quat::IDENTITY };
    // apply world-space deltas: upper gets r2*r0, lower gets r1 (in its own frame after upper change)
    let up_parent = tfs.get(upper).ok().and_then(|(_, p)| p.map(|p| p.parent()));
    let Some(up_parent) = up_parent else { return };
    let pw = world_of(up_parent, tfs);
    let upper_w = world_of(upper, tfs);
    let new_upper_w = (r2 * r0) * upper_w.rotation;
    if let Ok((mut t, _)) = tfs.get_mut(upper) {
        t.rotation = (pw.rotation.inverse() * new_upper_w).normalize();
    }
    let lower_w = world_of(lower, tfs);
    let upper_w2 = world_of(upper, tfs);
    // the lower joint's world rotation changed with its parent; apply r1 expressed after the parent rotation
    let new_lower_w = (r2 * r0) * r1 * (r2 * r0).inverse() * lower_w.rotation;
    if let Ok((mut t, _)) = tfs.get_mut(lower) {
        t.rotation = (upper_w2.rotation.inverse() * new_lower_w).normalize();
    }
}

pub struct AnimPlugin;
impl Plugin for AnimPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, drive_animators.in_set(crate::GameSet::Animate).run_if(resource_exists::<Libraries>)).add_systems(
            PostUpdate,
            procedural_layer
                .run_if(resource_exists::<Libraries>)
                .after(bevy::app::Animation)
                .before(bevy::transform::TransformSystem::TransformPropagate),
        );
    }
}
