"""Build one rigged, painted, animated character with Blender (bpy 5.3) and export GLB + .blend.

Usage (from repo root):
  python blender/build_character.py bao [--no-anim] [--preview out.png]
Pipeline (skills applied):
  sdf meshing -> decimate (blender-game-optimization) -> vertex-colour paint (blender-stylized-npr look)
  -> armature + membership skinning (blender-character-rigging rules: <=4 influences, normalised)
  -> animation library (blender-animation: one action per clip, loops checked)
  -> QA (blender-asset-qa) -> GLB export (blender-export-pipelines gltf preset settings)
"""
from __future__ import annotations

import argparse
import json
import math
import os
import sys
import time

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)

import bpy  # noqa: E402
from mathutils import Matrix, Vector, Quaternion  # noqa: E402

import sdf  # noqa: E402
from characters import ALL_CHARACTERS  # noqa: E402
from rig import bones as bone_table, BONE_ORDER  # noqa: E402

OUT_MODELS = os.path.join(ROOT, "game", "assets", "models", "characters")
OUT_BLEND = os.path.join(ROOT, "blender", "sources", "characters")


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.fps = 30
    s.unit_settings.system = "METRIC"
    s.unit_settings.scale_length = 1.0


def mesh_from_np(name, verts, faces):
    me = bpy.data.meshes.new(name)
    me.vertices.add(len(verts))
    me.vertices.foreach_set("co", verts.astype(np.float32).ravel())
    me.loops.add(faces.size)
    me.loops.foreach_set("vertex_index", faces.astype(np.int32).ravel())
    me.polygons.add(len(faces))
    me.polygons.foreach_set("loop_start", np.arange(0, faces.size, 3, dtype=np.int32))
    me.update(calc_edges=True)
    me.validate()
    return me


def link(ob):
    bpy.context.scene.collection.objects.link(ob)
    return ob


def apply_modifiers(ob):
    dg = bpy.context.evaluated_depsgraph_get()
    ev = ob.evaluated_get(dg)
    me = bpy.data.meshes.new_from_object(ev)
    old = ob.data
    ob.modifiers.clear()
    ob.data = me
    bpy.data.meshes.remove(old)


def np_verts(me):
    v = np.empty(len(me.vertices) * 3, np.float32)
    me.vertices.foreach_get("co", v)
    return v.reshape(-1, 3).astype(np.float64)


def set_smooth(me):
    me.polygons.foreach_set("use_smooth", np.ones(len(me.polygons), bool))


def set_colors(me, col):
    a = me.color_attributes.new("Color", "FLOAT_COLOR", "POINT")
    rgba = np.concatenate([col, np.ones((col.shape[0], 1))], axis=1).astype(np.float32)
    a.data.foreach_set("color", rgba.ravel())
    me.color_attributes.active_color = a


def material(name, rough=0.8, metal=0.0, emit=0.0, spec=0.5, coat=0.0):
    m = bpy.data.materials.get(name)
    if m:
        return m
    m = bpy.data.materials.new(name)
    nt = m.node_tree
    bsdf = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    ca = nt.nodes.new("ShaderNodeVertexColor")
    ca.layer_name = "Color"
    nt.links.new(ca.outputs["Color"], bsdf.inputs["Base Color"])
    bsdf.inputs["Roughness"].default_value = rough
    bsdf.inputs["Metallic"].default_value = metal
    bsdf.inputs["Specular IOR Level"].default_value = spec
    if coat:
        bsdf.inputs["Coat Weight"].default_value = coat
    if emit:
        nt.links.new(ca.outputs["Color"], bsdf.inputs["Emission Color"])
        bsdf.inputs["Emission Strength"].default_value = emit
    return m


MATS = {
    "fur": lambda c: material(f"M_{c}_Fur", rough=c_spec["fur_rough"]),
    "eye": lambda c: material("M_Eye", rough=0.08, spec=0.6, coat=1.0),
    "eyeglow": lambda c: material("M_EyeGlint", rough=0.1, emit=1.0),
    "metal": lambda c: material("M_Metal", rough=0.32, metal=1.0),
    "wood": lambda c: material("M_Wood", rough=0.7),
    "tusk": lambda c: material("M_Tusk", rough=0.35),
    "leather": lambda c: material("M_Leather", rough=0.55),
}
c_spec = {}


def build_armature(name, spec):
    B = bone_table(spec["P"], spec["J"])
    arm = bpy.data.armatures.new(name + "_Armature")
    ob = link(bpy.data.objects.new(name + "_Rig", arm))
    bpy.context.view_layer.objects.active = ob
    ob.select_set(True)
    with bpy.context.temp_override(object=ob, active_object=ob, selected_objects=[ob], selected_editable_objects=[ob]):
        bpy.ops.object.mode_set(mode="EDIT")
    for bn in BONE_ORDER:
        if bn not in B:
            continue
        h, t, parent, roll_axis = B[bn]
        eb = arm.edit_bones.new(bn)
        eb.head = Vector(h)
        eb.tail = Vector(t)
        eb.align_roll(Vector(roll_axis))
        if parent:
            eb.parent = arm.edit_bones[parent]
            eb.use_connect = False
        eb.use_deform = bn != "root"
    with bpy.context.temp_override(object=ob, active_object=ob, selected_objects=[ob], selected_editable_objects=[ob]):
        bpy.ops.object.mode_set(mode="OBJECT")
    for pb in ob.pose.bones:
        pb.rotation_mode = "QUATERNION"
    return ob


def skin(ob_mesh, rig, W, bone_names):
    for j, bn in enumerate(bone_names):
        col = W[:, j]
        idx = np.nonzero(col > 0)[0]
        if idx.size == 0:
            continue
        vg = ob_mesh.vertex_groups.new(name=bn)
        # group vertices by weight to minimise API calls
        for w in np.unique(np.round(col[idx], 3)):
            sel = idx[np.round(col[idx], 3) == w]
            vg.add(sel.tolist(), float(w), "REPLACE")
    mod = ob_mesh.modifiers.new("Armature", "ARMATURE")
    mod.object = rig
    ob_mesh.parent = rig


def build(name, anim=True, preview=None, lod=True):
    global c_spec
    t0 = time.time()
    reset()
    spec = ALL_CHARACTERS[name]()
    spec["key"] = name
    c_spec = spec
    cname = spec["name"]
    prims = spec["prims"]
    # ---------------------------------------------------------------- body mesh
    verts, faces = sdf.polygonize(prims, voxel=spec["voxel"])
    me = mesh_from_np(cname + "_Body", verts, faces)
    body = link(bpy.data.objects.new(cname + "_Body", me))
    sm = body.modifiers.new("Smooth", "SMOOTH")
    sm.factor, sm.iterations = 0.5, 3
    dec = body.modifiers.new("Decimate", "DECIMATE")
    dec.ratio = min(1.0, spec["target_tris"] / max(len(faces), 1))
    dec.use_symmetry, dec.symmetry_axis = True, "X"
    apply_modifiers(body)
    set_smooth(body.data)
    v = np_verts(body.data)
    col = sdf.paint(v, spec["base"], spec["layers"], noise=0.012)
    fidx = np.empty(len(body.data.polygons) * 3, np.int32)
    body.data.polygons.foreach_get("vertices", fidx) if all(len(pl.vertices) == 3 for pl in body.data.polygons) else None
    tri = np.array([list(pl.vertices)[:3] for pl in body.data.polygons], np.int64)
    col = sdf.smooth_colors(col, tri, iters=2, amount=0.5)
    set_colors(body.data, col)
    body.data.materials.append(MATS["fur"](cname))
    rig = build_armature(cname, spec)
    bnames = [b.name for b in rig.data.bones if b.use_deform]
    W = sdf.skin_weights(prims, v, bnames)
    skin(body, rig, W, bnames)
    # ---------------------------------------------------------------- separate rigid parts (eyes, props, armour)
    by_mat = {}
    for bone, prim, color, mat in spec["parts"]:
        lo, hi = prim.bounds()
        vox = float(np.clip((hi - lo).min() / 7.0, 0.0008, min(0.006, spec["voxel"] * 0.6)))
        pv, pf = sdf.polygonize([prim], voxel=vox, pad=max(0.004, vox * 2))
        by_mat.setdefault(mat, []).append((bone, pv, pf, color))
    part_objs = []
    for mat, items in by_mat.items():
        allv, allf, cols, bns = [], [], [], []
        off = 0
        for bone, pv, pf, color in items:
            allv.append(pv)
            allf.append(pf + off)
            off += len(pv)
            cols.append(np.tile(np.asarray(color, float), (len(pv), 1)))
            bns += [bone] * len(pv)
        pv = np.concatenate(allv)
        pf = np.concatenate(allf)
        pme = mesh_from_np(f"{cname}_{mat.capitalize()}", pv, pf)
        pob = link(bpy.data.objects.new(f"{cname}_{mat.capitalize()}", pme))
        if len(pf) > 4000:
            d = pob.modifiers.new("Decimate", "DECIMATE")
            d.ratio = max(0.15, 4000 / len(pf))
            apply_modifiers(pob)
            # recompute colour + bone by nearest original vertex
            nv = np_verts(pob.data)
            from scipy.spatial import cKDTree
            tree = cKDTree(pv)
            _, nn = tree.query(nv)
            c_all = np.concatenate(cols)[nn]
            b_all = [bns[i] for i in nn]
        else:
            c_all = np.concatenate(cols)
            b_all = bns
        set_smooth(pob.data)
        set_colors(pob.data, np.clip(c_all, 0, 10))
        pob.data.materials.append(MATS[mat](cname))
        Wp = np.zeros((len(b_all), len(bnames)))
        bidx = {b: i for i, b in enumerate(bnames)}
        for i, b in enumerate(b_all):
            Wp[i, bidx[b]] = 1.0
        skin(pob, rig, Wp, bnames)
        part_objs.append(pob)
    meshes = [body] + part_objs
    # ---------------------------------------------------------------- LOD1 for distant crowds (game-optimization)
    if lod:
        lod1 = body.copy()
        lod1.data = body.data.copy()
        lod1.name = cname + "_Body_LOD1"
        link(lod1)
        d = lod1.modifiers.new("Decimate", "DECIMATE")
        d.ratio = 0.3
        d.use_symmetry = True
        # keep armature modifier last so decimate applies to rest shape
        lod1.modifiers.move(len(lod1.modifiers) - 1, 0)
        arm_mod = lod1.modifiers["Armature"]
        lod1.modifiers.remove(arm_mod)
        apply_modifiers(lod1)
        m2 = lod1.modifiers.new("Armature", "ARMATURE")
        m2.object = rig
        lod1.parent = rig
        meshes.append(lod1)
    stats = {"name": cname, "body_tris": len(body.data.polygons), "parts": {o.name: len(o.data.polygons) for o in part_objs},
             "bones": len(rig.data.bones), "height_m": round(float(v[:, 2].max()), 3)}
    # ---------------------------------------------------------------- animation
    if anim:
        import anim as A
        stats["clips"] = A.build_clips(rig, spec)
    rig.data.pose_position = "POSE"
    if preview:
        render_preview(rig, meshes, preview)
    stats["build_s"] = round(time.time() - t0, 1)
    return rig, meshes, stats


def export(name, rig, meshes):
    os.makedirs(OUT_MODELS, exist_ok=True)
    os.makedirs(OUT_BLEND, exist_ok=True)
    for o in bpy.context.scene.objects:
        o.select_set(False)
    for o in [rig] + meshes:
        o.select_set(True)
    bpy.context.view_layer.objects.active = rig
    path = os.path.join(OUT_MODELS, f"{name}.glb")
    # gltf preset from blender-export-pipelines (GLTF_BASE) + per-clip actions
    bpy.ops.export_scene.gltf(filepath=path, use_selection=True, export_format="GLB", export_yup=True, export_apply=False,
                              export_texcoords=False, export_normals=True, export_tangents=False,
                              export_materials="EXPORT", export_vertex_color="ACTIVE", export_animations=True,
                              export_animation_mode="ACTIONS", export_force_sampling=True, export_skins=True,
                              export_morph=False, export_influence_nb=4, export_def_bones=True, export_extras=False,
                              export_cameras=False, export_lights=False, export_reset_pose_bones=True,
                              export_optimize_animation_size=True, export_anim_single_armature=True)
    blend = os.path.join(OUT_BLEND, f"{name}.blend")
    bpy.ops.wm.save_as_mainfile(filepath=blend, compress=True)
    return path, os.path.getsize(path), blend


def render_preview(rig, meshes, out, frames=None, size=360, closeup=True):
    """Cycles CPU contact sheet (headless; no GPU here) - blender-lighting-lookdev 3-point rig."""
    sc = bpy.context.scene
    sc.render.engine = "CYCLES"
    sc.cycles.samples = 12
    sc.cycles.use_denoising = True
    sc.render.resolution_x = size
    sc.render.resolution_y = size
    sc.render.film_transparent = False
    try:
        sc.view_settings.view_transform = "AgX"
    except TypeError:
        pass
    world = bpy.data.worlds.new("W")
    sc.world = world
    bg = next(n for n in world.node_tree.nodes if n.type == "BACKGROUND")
    bg.inputs["Color"].default_value = (0.55, 0.65, 0.8, 1)
    bg.inputs["Strength"].default_value = 0.6
    zs = [(o.matrix_world @ Vector(c)).z for o in meshes for c in o.bound_box]
    h = max(zs)
    for nm, rot, en in (("Key", (50, 0, -35), 4.0), ("Rim", (60, 0, 150), 3.0)):
        ld = bpy.data.lights.new(nm, "SUN")
        ld.energy = en
        lo = link(bpy.data.objects.new(nm, ld))
        lo.rotation_euler = [math.radians(a) for a in rot]
    cam_d = bpy.data.cameras.new("Cam")
    cam_d.lens = 70
    cam = link(bpy.data.objects.new("Cam", cam_d))
    sc.camera = cam
    from PIL import Image
    tiles = []
    views = frames or [(0, 0), (35, 0), (90, 0), (180, 0)]
    if closeup:
        views = list(views) + [("face", 0)]
    for yaw, frame in views:
        sc.frame_set(frame)
        if yaw == "face":
            hz = h * 0.84
            cam.location = (h * 0.12, -h * 0.75, hz + h * 0.03)
            d = Vector((0, 0, hz)) - cam.location
        else:
            r = h * 2.3
            a = math.radians(yaw)
            cam.location = (r * math.sin(a), -r * math.cos(a), h * 0.6)
            d = Vector((0, 0, h * 0.5)) - cam.location
        cam.rotation_euler = d.to_track_quat("-Z", "Y").to_euler()
        p = os.path.join(os.path.dirname(out), f"_tile_{yaw}_{frame}.png")
        sc.render.filepath = p
        bpy.ops.render.render(write_still=True)
        tiles.append(Image.open(p).convert("RGB"))
    sheet = Image.new("RGB", (size * len(tiles), size))
    for i, t in enumerate(tiles):
        sheet.paste(t, (i * size, 0))
    sheet.save(out)
    for i, (yaw, frame) in enumerate(views):
        os.remove(os.path.join(os.path.dirname(out), f"_tile_{yaw}_{frame}.png"))


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("names", nargs="*", default=list(ALL_CHARACTERS))
    ap.add_argument("--no-anim", action="store_true")
    ap.add_argument("--preview", default=None)
    ap.add_argument("--preview-frames", default=None, help="json list of [yaw, frame]")
    ap.add_argument("--no-export", action="store_true")
    a = ap.parse_args()
    report = {}
    for n in a.names:
        rig, meshes, st = build(n, anim=not a.no_anim, preview=None)
        if a.preview:
            out = a.preview.replace("{name}", n)
            fr = json.loads(a.preview_frames) if a.preview_frames else None
            render_preview(rig, meshes, out, frames=fr)
            st["preview"] = out
        if not a.no_export:
            path, size, blend = export(n, rig, meshes)
            st.update(glb=os.path.relpath(path, ROOT), glb_bytes=size, blend=os.path.relpath(blend, ROOT))
        report[n] = st
        print("@@CHAR@@" + json.dumps(st))
