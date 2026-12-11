"""Environment kit for Bamboo Fist (blender-environment-kits + blender-game-optimization skills).

Builds every static asset procedurally in Blender 5.3 and exports one GLB per asset, plus LOD1 meshes
for vegetation/mountains and a colliders.json the game uses for collision. Architecture follows a
metric grid (1 m modules, 0.18 m stair rise); all assets use vertex colours on a few shared materials
so the engine can batch them.

Usage: python blender/env_kit.py [asset ...]
"""
from __future__ import annotations

import json
import math
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)
import bpy  # noqa: E402

import sdf  # noqa: E402
from sdf import srgb  # noqa: E402

OUT = os.path.join(ROOT, "game", "assets", "models", "env")
OUT_BLEND = os.path.join(ROOT, "blender", "sources", "env")
COLLIDERS = {}


# ===================================================================================== mesh builder
class MB:
    """Accumulates triangles with per-vertex colours, grouped by material."""

    def __init__(self):
        self.parts = {}

    def _p(self, mat):
        return self.parts.setdefault(mat, {"v": [], "f": [], "c": [], "n": 0, "smooth": []})

    def tri_mesh(self, verts, faces, color, mat="opaque", smooth=False):
        p = self._p(mat)
        verts = np.asarray(verts, float)
        faces = np.asarray(faces, int)
        col = np.asarray(color, float)
        if col.ndim == 1:
            col = np.tile(col, (len(verts), 1))
        p["v"].append(verts)
        p["f"].append(faces + p["n"])
        p["c"].append(col)
        p["smooth"].append(np.full(len(faces), smooth))
        p["n"] += len(verts)

    def grid(self, fn, nu, nv, color_fn, mat="opaque", smooth=True, closed_u=False):
        """Parametric surface fn(u,v)->xyz on [0,1]^2."""
        us = np.linspace(0, 1, nu + 1)
        vs = np.linspace(0, 1, nv + 1)
        U, Vv = np.meshgrid(us, vs, indexing="ij")
        P = fn(U, Vv).reshape(-1, 3)
        C = color_fn(U.ravel(), Vv.ravel(), P)
        faces = []
        W = nv + 1
        for i in range(nu):
            for j in range(nv):
                a, b, c, d = i * W + j, (i + 1) * W + j, (i + 1) * W + j + 1, i * W + j + 1
                faces += [(a, b, c), (a, c, d)]
        self.tri_mesh(P, faces, C, mat, smooth)

    def box(self, c, h, color, mat="opaque", rot=0.0, color_fn=None):
        """Axis box (Blender coords) with optional Z rotation (deg). Flat shaded, separate face verts."""
        cx, cy, cz = c
        hx, hy, hz = h
        corners = np.array([[sx * hx, sy * hy, sz * hz] for sz in (-1, 1) for sy in (-1, 1) for sx in (-1, 1)], float)
        r = math.radians(rot)
        R = np.array([[math.cos(r), -math.sin(r), 0], [math.sin(r), math.cos(r), 0], [0, 0, 1]])
        corners = corners @ R.T + np.array(c, float)
        quads = [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)]
        V, F = [], []
        for q in quads:
            base = len(V)
            V += [corners[i] for i in q]
            F += [(base, base + 1, base + 2), (base, base + 2, base + 3)]
        V = np.array(V)
        col = color_fn(V) if color_fn else np.tile(np.asarray(color, float), (len(V), 1))
        self.tri_mesh(V, F, col, mat, smooth=False)

    def cyl(self, a, b, r, color, seg=12, mat="opaque", r2=None, cap=True, smooth=True):
        a, b = np.asarray(a, float), np.asarray(b, float)
        r2 = r if r2 is None else r2
        d = b - a
        L = np.linalg.norm(d)
        d /= L
        t = np.array([1.0, 0, 0]) if abs(d[0]) < 0.9 else np.array([0, 1.0, 0])
        u = np.cross(d, t)
        u /= np.linalg.norm(u)
        w = np.cross(d, u)
        V, F = [], []
        for i in range(seg):
            ang = 2 * math.pi * i / seg
            off = u * math.cos(ang) + w * math.sin(ang)
            V.append(a + off * r)
            V.append(b + off * r2)
        for i in range(seg):
            j = (i + 1) % seg
            F += [(2 * i, 2 * j, 2 * j + 1), (2 * i, 2 * j + 1, 2 * i + 1)]
        if cap:
            ca = len(V)
            V.append(a)
            cb = len(V)
            V.append(b)
            for i in range(seg):
                j = (i + 1) % seg
                F += [(ca, 2 * j, 2 * i), (cb, 2 * i + 1, 2 * j + 1)]
        col = color if np.ndim(color) == 2 else np.tile(np.asarray(color, float), (len(V), 1))
        self.tri_mesh(np.array(V), F, col, mat, smooth)

    def sdf_part(self, prims, color_fn, voxel, target=None, mat="opaque"):
        v, f = sdf.polygonize(prims, voxel=voxel)
        self.tri_mesh(v, f, color_fn(v), mat, smooth=True)
        return len(f)

    def to_object(self, name, decimate=None):
        objs = []
        for mat, p in self.parts.items():
            V = np.concatenate(p["v"])
            F = np.concatenate(p["f"])
            C = np.concatenate(p["c"])
            sm = np.concatenate(p["smooth"])
            me = bpy.data.meshes.new(f"{name}_{mat}")
            me.vertices.add(len(V))
            me.vertices.foreach_set("co", V.astype(np.float32).ravel())
            me.loops.add(F.size)
            me.loops.foreach_set("vertex_index", F.astype(np.int32).ravel())
            me.polygons.add(len(F))
            me.polygons.foreach_set("loop_start", np.arange(0, F.size, 3, dtype=np.int32))
            me.update(calc_edges=True)
            me.validate()
            me.polygons.foreach_set("use_smooth", sm.astype(bool)[: len(me.polygons)])
            a = me.color_attributes.new("Color", "FLOAT_COLOR", "POINT")
            rgba = np.concatenate([C, np.ones((len(C), 1))], 1).astype(np.float32)
            a.data.foreach_set("color", rgba.ravel())
            me.color_attributes.active_color = a
            ob = bpy.data.objects.new(f"{name}_{mat}", me)
            bpy.context.scene.collection.objects.link(ob)
            ob.data.materials.append(MATERIALS[mat]())
            if decimate and len(F) > decimate:
                d = ob.modifiers.new("Dec", "DECIMATE")
                d.ratio = decimate / len(F)
                dg = bpy.context.evaluated_depsgraph_get()
                nm = bpy.data.meshes.new_from_object(ob.evaluated_get(dg))
                ob.modifiers.clear()
                ob.data = nm
            objs.append(ob)
        return objs


def mat(name, rough=0.8, metal=0.0, emit=0.0, alpha=None):
    def make():
        m = bpy.data.materials.get(name)
        if m:
            return m
        m = bpy.data.materials.new(name)
        nt = m.node_tree
        b = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
        ca = nt.nodes.new("ShaderNodeVertexColor")
        ca.layer_name = "Color"
        nt.links.new(ca.outputs["Color"], b.inputs["Base Color"])
        b.inputs["Roughness"].default_value = rough
        b.inputs["Metallic"].default_value = metal
        if emit:
            nt.links.new(ca.outputs["Color"], b.inputs["Emission Color"])
            b.inputs["Emission Strength"].default_value = emit
        if alpha is not None:
            m.surface_render_method = "DITHERED"
        return m
    return make


MATERIALS = {
    "opaque": mat("M_Env", 0.85),
    "glossy": mat("M_EnvGlazed", 0.35),
    "metal": mat("M_EnvMetal", 0.35, 1.0),
    "glow": mat("M_EnvGlow", 0.6, emit=2.5),
    "foliage": mat("M_Foliage", 0.75),
}


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def export(name, objs, colliders=None):
    os.makedirs(OUT, exist_ok=True)
    os.makedirs(OUT_BLEND, exist_ok=True)
    for o in bpy.context.scene.objects:
        o.select_set(o in objs)
    path = os.path.join(OUT, f"{name}.glb")
    bpy.ops.export_scene.gltf(filepath=path, use_selection=True, export_format="GLB", export_yup=True,
                              export_apply=True, export_texcoords=False, export_normals=True, export_materials="EXPORT",
                              export_vertex_color="ACTIVE", export_animations=False, export_skins=False, export_morph=False,
                              export_cameras=False, export_lights=False)
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT_BLEND, f"{name}.blend"), compress=True)
    if colliders is not None:
        COLLIDERS[name] = colliders
    tris = sum(len(o.data.polygons) for o in objs)
    print(f"@@ENV@@ {name} tris={tris} bytes={os.path.getsize(path)}")
    return tris


# ===================================================================================== palette
C = {k: srgb(v) for k, v in dict(
    plaster="#ece3cf", plaster2="#e2d4b5", wood="#5a3422", wood_dark="#3a2016", red="#a8261c", red_dark="#7a1a14",
    gold="#e0b043", tile="#3d5a5a", tile2="#2c4547", tile_gold="#c98f2a", tile_gold2="#a8701c", tile_green="#3f6b4a",
    stone="#8e8a80", stone2="#6f6b63", stone_light="#b5afa2", lattice="#2a1a12", paper="#f1e2b8", lantern="#e8432c",
    bronze="#8a6a2c", rope="#b89a64", cloth_blue="#3a5a8c", cloth_red="#b03a2a", straw="#c9a75a",
).items()}


def noise3(P, s=1.0, seed=0):
    x, y, z = P[..., 0] * s + seed, P[..., 1] * s + seed * 1.7, P[..., 2] * s
    return (np.sin(x * 1.7 + np.sin(y * 2.3)) * np.sin(y * 1.9 + np.sin(z * 1.3)) * np.sin(z * 2.1 + np.sin(x * 1.1))
            + 0.5 * np.sin(x * 4.1 + y * 3.7) * np.sin(z * 3.3 - y * 2.9))


def vary(col, P, amt=0.08, s=3.0, seed=0):
    n = noise3(P, s, seed)
    return np.clip(col[None, :] * (1 + amt * n[:, None]), 0, 1)


# ===================================================================================== architecture pieces
def roof(mb, cx, cy, z0, hx, hy, over=1.0, h=2.2, up=0.7, sag=1.7, tile=C["tile"], tile2=C["tile2"], ridge_col=None, nu=80, nv=14,
         hip=True):
    """Curved hip roof with upturned eave corners and corrugated tile channels.
    (cx,cy) centre, z0 eave height, hx/hy wall half extents (x is the long side)."""
    ex, ey = hx + over, hy + over
    rx = max(hx - hy, 0.0) if hip else hx + over * 0.6
    ridge_col = C["tile2"] * 0.7 if ridge_col is None else ridge_col

    def side(axis_long, sign):
        # returns surface fn for one roof face
        def fn(U, Vv):
            u = U * 2 - 1
            if axis_long:  # front/back faces
                e = np.stack([u * ex, np.full_like(u, sign * ey)], -1)
                r = np.stack([u * rx, np.zeros_like(u)], -1)
            else:  # hip ends
                e = np.stack([np.full_like(u, sign * ex), u * ey], -1)
                r = np.stack([np.full_like(u, sign * rx), np.zeros_like(u)], -1)
            xy = e * (1 - Vv[..., None]) + r * Vv[..., None]
            z = z0 + h * (Vv ** sag)
            corner = np.abs(u) ** 6
            z = z + up * corner * (1 - Vv) ** 2.5
            # tile channels running down-slope
            along = (u * (ex if axis_long else ey))
            z = z + 0.045 * np.abs(np.sin(along * math.pi * 2.6)) * (Vv < 0.985)
            return np.stack([xy[..., 0] + cx, xy[..., 1] + cy, z], -1)
        return fn

    def col(U, Vv, P):
        along = (U * 2 - 1) * 10
        stripe = (np.sin(along * math.pi * 2.6 / 10 * (ex)) > 0).astype(float)
        c = tile[None] * (0.85 + 0.15 * stripe[:, None])
        eave = (Vv < 0.06)[:, None]
        c = np.where(eave, tile2[None] * 0.8, c)
        return vary(c[0] if False else tile, P, 0.06, 1.3) * (0.82 + 0.18 * stripe[:, None]) * np.where(eave, 0.75, 1.0)

    faces = [(True, -1), (True, 1)] + ([(False, -1), (False, 1)] if hip else [])
    for ax, sg in faces:
        mb.grid(side(ax, sg), nu if ax else max(nu // 2, 20), nv, col, smooth=True)
        # underside (wood soffit) - slightly below, reversed winding
        def under(U, Vv, f=side(ax, sg)):
            P = f(U, 1 - Vv)
            P[..., 2] -= 0.18
            return P
        mb.grid(under, 24, 4, lambda U, Vv, P: np.tile(C["wood"], (len(U), 1)), smooth=True)
    if not hip:  # gable end walls (triangles)
        for sg in (-1, 1):
            pts = np.array([[cx + sg * (hx + 0.05), cy - hy, z0 + 0.1], [cx + sg * (hx + 0.05), cy + hy, z0 + 0.1],
                            [cx + sg * (hx + 0.05), cy, z0 + h * 0.95]])
            mb.tri_mesh(pts, [(0, 1, 2) if sg > 0 else (0, 2, 1)], C["plaster"], smooth=False)
    # main ridge with curled ends
    zr = z0 + h
    mb.box((cx, cy, zr + 0.12), (rx + 0.15, 0.16, 0.16), ridge_col)
    for sg in (-1, 1):
        mb.cyl((cx + sg * (rx + 0.1), cy, zr + 0.1), (cx + sg * (rx + 0.45), cy, zr + 0.65), 0.12, ridge_col, seg=8, r2=0.05)
    if hip:  # hip ridges down to the corners
        for sx in (-1, 1):
            for sy in (-1, 1):
                a = np.array([cx + sx * rx, cy, zr + 0.08])
                b = np.array([cx + sx * ex, cy + sy * ey, z0 + up + 0.15])
                mid = (a + b) / 2 + np.array([0, 0, -h * 0.18])
                mb.cyl(a, mid, 0.09, ridge_col, seg=6)
                mb.cyl(mid, b, 0.09, ridge_col, seg=6, r2=0.07)
                mb.cyl(b, b + np.array([sx * 0.25, sy * 0.25, 0.35]), 0.07, ridge_col, seg=6, r2=0.03)


def wall_color(c0, c1, hx, hy, z0, z1):
    """Plaster panels framed by dark timber posts and beams."""
    def f(V):
        x, y, z = V[:, 0], V[:, 1], V[:, 2]
        frame = (np.abs(np.abs(x) - hx) < 0.25) | (np.abs(np.abs(y) - hy) < 0.25) | (z < z0 + 0.35) | (z > z1 - 0.3)
        return np.where(frame[:, None], C["wood"][None], C["plaster"][None])
    return f


def building_body(mb, cx, cy, hx, hy, z0, z1, door_side=-1, windows=True, pillar_col=C["red"]):
    # walls: subdivided panels so the vertex-coloured timber frame / plaster resolves (0.12 m grid)
    def cf(V, z0=z0, z1=z1):
        z = V[:, 2]
        lx, ly = np.abs(V[:, 0] - cx), np.abs(V[:, 1] - cy)
        post = ((hx - lx) < 0.28) & ((hy - ly) < 0.28) | (np.abs(np.mod(V[:, 0] - cx + 50.0, 2.0) - 1.0) < 0.1) & ((hy - ly) < 0.05) \
            | (np.abs(np.mod(V[:, 1] - cy + 50.0, 2.0) - 1.0) < 0.1) & ((hx - lx) < 0.05)
        beam = (z < z0 + 0.45) | (z > z1 - 0.4) | ((z > z0 + (z1 - z0) * 0.55) & (z < z0 + (z1 - z0) * 0.55 + 0.14))
        frame = post | beam
        return np.where(frame[:, None], vary(C["wood"], V, 0.08, 3.0), vary(C["plaster"], V, 0.05, 1.2))
    for (ox, oy, dx, dy, L) in ((-hx, -hy, 1, 0, 2 * hx), (hx, hy, -1, 0, 2 * hx), (-hx, hy, 0, -1, 2 * hy), (hx, -hy, 0, 1, 2 * hy)):
        nu = max(8, int(L / 0.12))
        nv = max(8, int((z1 - z0) / 0.12))
        def fn(U, Vv, ox=ox, oy=oy, dx=dx, dy=dy, L=L):
            return np.stack([cx + ox + dx * U * L, cy + oy + dy * U * L, z0 + Vv * (z1 - z0)], -1)
        mb.grid(fn, nu, nv, lambda U, Vv, P: cf(P), smooth=False)
    # corner + front pillars
    for sx in (-1, 1):
        for sy in (-1, 1):
            mb.cyl((cx + sx * (hx + 0.05), cy + sy * (hy + 0.05), z0), (cx + sx * (hx + 0.05), cy + sy * (hy + 0.05), z1 + 0.15), 0.2, pillar_col, seg=10)
    # door (front = -y in Blender = faces +Z in game after export)
    dy = cy + door_side * (hy + 0.14)
    mb.box((cx, dy, z0 + 1.15), (0.75, 0.04, 1.15), C["red"], color_fn=lambda V: np.where(
        (np.abs(V[:, 0] - cx) < 0.03)[:, None], C["wood_dark"][None], vary(C["red"], V, 0.06, 4)))
    mb.box((cx, dy, z0 + 2.4), (0.95, 0.06, 0.12), C["wood_dark"])
    if windows:
        for wx in (-1, 1):
            if hx > 1.8:
                wcx = cx + wx * min(hx * 0.6, hx - 0.9)
                def lat(V, wcx=wcx):
                    g = (np.abs(np.sin((V[:, 0] - wcx) * 14)) < 0.35) | (np.abs(np.sin((V[:, 2]) * 14)) < 0.35)
                    return np.where(g[:, None], C["wood"][None], C["paper"][None] * 0.9)
                mb.box((wcx, dy, z0 + 1.6), (0.55, 0.03, 0.5), C["paper"], color_fn=lat)


def platform(mb, cx, cy, hx, hy, h, col=C["stone"], steps_side=-1):
    mb.box((cx, cy, h / 2), (hx, hy, h / 2), col, color_fn=lambda V: np.where((V[:, 2] > h - 0.05)[:, None], vary(C["stone_light"], V, 0.08, 1.5), vary(col, V, 0.1, 2)))
    n = max(1, int(round(h / 0.18)))
    for i in range(n):
        z = (i + 0.5) * h / n
        d = (n - i) * 0.3
        mb.box((cx, cy + steps_side * (hy + d / 2), z / 2 + 0.0), (1.4, d / 2, z / 2), C["stone_light"])


# ===================================================================================== assets
def house(variant=0):
    reset()
    mb = MB()
    hx, hy = (4.0, 3.0) if variant == 0 else (5.0, 3.5) if variant == 1 else (3.0, 2.5)
    plat = 0.6
    platform(mb, 0, 0, hx + 0.8, hy + 0.8, plat)
    z1 = plat + 3.2
    building_body(mb, 0, 0, hx, hy, plat, z1)
    tile = [C["tile"], C["tile_green"], C["tile"]][variant]
    roof(mb, 0, 0, z1, hx, hy, over=1.1, h=2.4 if variant != 2 else 2.0, up=0.75, tile=tile, hip=variant != 2)
    if variant == 1:  # second storey + upper roof (shop house)
        building_body(mb, 0, 0, hx - 1.2, hy - 1.0, z1 + 0.9, z1 + 3.4, windows=True)
        roof(mb, 0, 0, z1 + 3.4, hx - 1.2, hy - 1.0, over=0.9, h=2.0, up=0.6, tile=tile)
    # hanging lanterns at the door
    for sx in (-1.6, 1.6):
        lantern_at(mb, (sx, -(hy + 0.9), z1 - 0.2))
    objs = mb.to_object(f"house_{variant}")
    objs += make_lod(objs, 0.18)
    return export(f"house_{variant}", objs, [{"type": "box", "c": [0, 0, (z1) / 2], "h": [hx + 0.35, hy + 0.35, z1 / 2]},
                                             {"type": "box", "c": [0, 0, plat / 2], "h": [hx + 0.8, hy + 0.8, plat / 2], "walkable": True}])


def lantern_at(mb, p, s=1.0, col=None):
    x, y, z = p
    col = C["lantern"] if col is None else col
    mb.cyl((x, y, z + 0.55 * s), (x, y, z + 0.38 * s), 0.015 * s, C["wood_dark"], seg=4)
    prims = [sdf.ellipsoid(None, (x, y, z), (0.24 * s, 0.24 * s, 0.32 * s))]
    def cf(V):
        rib = (np.abs(np.sin(np.arctan2(V[:, 1] - y, V[:, 0] - x) * 6)) < 0.15)
        return np.where(rib[:, None], col[None] * 0.5, col[None] * 1.4)
    mb.sdf_part(prims, cf, voxel=0.04 * s, mat="glow")
    mb.cyl((x, y, z - 0.36 * s), (x, y, z - 0.3 * s), 0.12 * s, C["wood_dark"], seg=8)
    mb.cyl((x, y, z + 0.36 * s), (x, y, z + 0.3 * s), 0.12 * s, C["wood_dark"], seg=8)
    mb.cyl((x, y, z - 0.36 * s), (x, y, z - 0.7 * s), 0.02 * s, C["gold"], seg=4, r2=0.06 * s)


def temple_hall():
    reset()
    mb = MB()
    hx, hy = 9.0, 6.0
    plat = 1.8
    platform(mb, 0, 0, hx + 2.5, hy + 2.5, plat)
    z1 = plat + 5.0
    # inner walls set back, front colonnade of red pillars
    building_body(mb, 0, 0.8, hx - 1.0, hy - 1.2, plat, z1, windows=True)
    for i in range(-3, 4):
        mb.cyl((i * 2.6, -hy - 0.2, plat), (i * 2.6, -hy - 0.2, z1 + 0.2), 0.32, C["red"], seg=14)
        mb.cyl((i * 2.6, -hy - 0.2, plat), (i * 2.6, -hy - 0.2, plat + 0.35), 0.48, C["stone_light"], seg=14)
    mb.box((0, -hy - 0.2, z1 + 0.35), (hx + 0.4, 0.3, 0.35), C["wood"], color_fn=lambda V: np.where(
        (np.abs(np.sin(V[:, 0] * 2.2)) > 0.8)[:, None], C["gold"][None], np.tile(C["cloth_blue"], (len(V), 1))))
    roof(mb, 0, 0, z1 + 0.7, hx, hy, over=2.0, h=2.2, up=1.0, sag=1.4, tile=C["tile_gold"], tile2=C["tile_gold2"], ridge_col=C["tile_gold2"])
    roof(mb, 0, 0, z1 + 3.1, hx - 2.6, hy - 2.4, over=1.6, h=3.0, up=0.9, sag=1.8, tile=C["tile_gold"], tile2=C["tile_gold2"], ridge_col=C["tile_gold2"])
    # nameboard
    mb.box((0, -hy - 0.5, z1 + 2.2), (1.6, 0.08, 0.6), C["red_dark"], color_fn=lambda V: np.where(
        (np.abs(V[:, 2] - (z1 + 2.2)) < 0.42)[:, None] & (np.abs(V[:, 0]) < 1.4)[:, None], C["gold"][None] * 0.9, C["red_dark"][None]))
    for sx in (-6.5, -2.0, 2.0, 6.5):
        lantern_at(mb, (sx, -hy - 0.9, z1 - 0.4), s=1.3)
    # incense burner in front
    mb.cyl((0, -hy - 6.5, 0), (0, -hy - 6.5, 1.0), 0.6, C["bronze"], seg=12, r2=0.8, mat="metal")
    mb.cyl((0, -hy - 6.5, 1.0), (0, -hy - 6.5, 1.15), 0.85, C["bronze"], seg=12, mat="metal")
    objs = mb.to_object("temple_hall")
    objs += make_lod(objs, 0.18)
    return export("temple_hall", objs, [{"type": "box", "c": [0, 0.8, z1 / 2], "h": [hx - 0.6, hy - 0.8, z1 / 2]},
                                        {"type": "box", "c": [0, 0, plat / 2], "h": [hx + 2.5, hy + 2.5, plat / 2], "walkable": True},
                                        {"type": "cyl", "c": [0, -hy - 6.5, 0.6], "r": 0.85, "h": 0.6}]
                  + [{"type": "cyl", "c": [i * 2.6, -hy - 0.2, z1 / 2], "r": 0.4, "h": z1 / 2} for i in range(-3, 4)])


def pagoda():
    reset()
    mb = MB()
    platform(mb, 0, 0, 4.2, 4.2, 0.8)
    z = 0.8
    w = 3.0
    for tier in range(5):
        hgt = 3.0 if tier == 0 else 2.2
        building_body(mb, 0, 0, w, w, z, z + hgt, windows=tier == 0, door_side=-1)
        roof(mb, 0, 0, z + hgt, w, w, over=1.2 - tier * 0.08, h=1.0 if tier < 4 else 2.6, up=0.7, sag=1.5,
             tile=C["tile_green"] if tier % 2 else C["tile"], nu=50, hip=True)
        for sx in (-1, 1):
            for sy in (-1, 1):
                lantern_at(mb, (sx * (w + 1.0), sy * (w + 1.0), z + hgt + 0.3), s=0.6)
        z += hgt + (1.0 if tier < 4 else 0)
        w *= 0.82
    mb.cyl((0, 0, z + 2.5), (0, 0, z + 5.0), 0.12, C["gold"], seg=8, mat="metal")
    for k in range(5):
        mb.cyl((0, 0, z + 2.7 + k * 0.45), (0, 0, z + 2.82 + k * 0.45), 0.35 - k * 0.04, C["gold"], seg=10, mat="metal")
    objs = mb.to_object("pagoda", decimate=None)
    for o in objs:
        if "glow" in o.name and len(o.data.polygons) > 3000:
            d = o.modifiers.new("Dec", "DECIMATE"); d.ratio = 3000 / len(o.data.polygons)
            dg = bpy.context.evaluated_depsgraph_get(); nm = bpy.data.meshes.new_from_object(o.evaluated_get(dg)); o.modifiers.clear(); o.data = nm
    objs += make_lod(objs, 0.18)
    return export("pagoda", objs, [{"type": "box", "c": [0, 0, 6], "h": [3.3, 3.3, 6]},
                                   {"type": "box", "c": [0, 0, 0.4], "h": [4.2, 4.2, 0.4], "walkable": True}])


def gate():
    reset()
    mb = MB()
    for x in (-4.5, -1.6, 1.6, 4.5):
        top = 6.0 if abs(x) < 2 else 4.8
        mb.cyl((x, 0, 0), (x, 0, top), 0.3, C["red"], seg=12)
        mb.box((x, 0, 0.5), (0.5, 0.5, 0.5), C["stone"])
    mb.box((0, 0, 5.2), (2.0, 0.35, 0.45), C["red_dark"], color_fn=lambda V: np.where((np.abs(V[:, 0]) < 1.3)[:, None] & (np.abs(V[:, 2] - 5.2) < 0.3)[:, None], C["gold"][None], C["red_dark"][None]))
    mb.box((-3.05, 0, 4.3), (1.6, 0.3, 0.3), C["cloth_blue"])
    mb.box((3.05, 0, 4.3), (1.6, 0.3, 0.3), C["cloth_blue"])
    roof(mb, 0, 0, 6.0, 2.2, 0.5, over=0.8, h=1.1, up=0.6, tile=C["tile_green"], nu=40, nv=8, hip=True)
    for sx in (-3.05, 3.05):
        roof(mb, sx, 0, 4.8, 1.6, 0.45, over=0.6, h=0.8, up=0.45, tile=C["tile_green"], nu=30, nv=6, hip=True)
    objs = mb.to_object("gate")
    return export("gate", objs, [{"type": "cyl", "c": [x, 0, 3], "r": 0.5, "h": 3} for x in (-4.5, -1.6, 1.6, 4.5)])


def pavilion():
    reset()
    mb = MB()
    platform(mb, 0, 0, 3.0, 3.0, 0.5, steps_side=-1)
    for sx in (-1, 1):
        for sy in (-1, 1):
            mb.cyl((sx * 2.2, sy * 2.2, 0.5), (sx * 2.2, sy * 2.2, 3.4), 0.18, C["red"], seg=10)
    for sx, sy, hx, hy in ((0, -2.2, 2.2, 0.08), (0, 2.2, 2.2, 0.08), (-2.2, 0, 0.08, 2.2), (2.2, 0, 0.08, 2.2)):
        mb.box((sx, sy, 3.25), (hx, hy, 0.15), C["wood"])
        if sy != -2.2:
            mb.box((sx, sy, 0.95), (hx, hy, 0.06), C["red_dark"])
    mb.box((0, 0, 0.95), (0.6, 0.6, 0.45), C["stone_light"])  # stone table
    roof(mb, 0, 0, 3.4, 2.2, 2.2, over=1.0, h=2.4, up=0.8, sag=1.4, tile=C["tile_green"], nu=40, hip=True)
    lantern_at(mb, (0, 0, 2.9), s=0.8)
    objs = mb.to_object("pavilion")
    return export("pavilion", objs, [{"type": "cyl", "c": [sx * 2.2, sy * 2.2, 2], "r": 0.25, "h": 2} for sx in (-1, 1) for sy in (-1, 1)]
                  + [{"type": "box", "c": [0, 0, 0.25], "h": [3.0, 3.0, 0.25], "walkable": True}, {"type": "box", "c": [0, 0, 0.9], "h": [0.6, 0.6, 0.45]}])


def bell_tower():
    reset()
    mb = MB()
    platform(mb, 0, 0, 2.8, 2.8, 1.2)
    for sx in (-1, 1):
        for sy in (-1, 1):
            mb.cyl((sx * 2.0, sy * 2.0, 1.2), (sx * 2.0, sy * 2.0, 5.2), 0.2, C["red"], seg=10)
    mb.box((0, 0, 4.6), (2.0, 0.12, 0.12), C["wood"])
    prims = [sdf.capsule(None, (0, 0, 4.3), (0, 0, 2.6), 0.45, 0.85), sdf.capsule(None, (0, 0, 4.4), (0, 0, 2.6), 0.3, 0.7, negative=True)]
    mb.sdf_part([sdf.capsule(None, (0, 0, 4.3), (0, 0, 2.65), 0.45, 0.82)], lambda V: vary(C["bronze"], V, 0.15, 6), voxel=0.05, mat="metal")
    roof(mb, 0, 0, 5.2, 2.0, 2.0, over=1.0, h=2.0, up=0.7, tile=C["tile"], nu=40, hip=True)
    objs = mb.to_object("bell_tower")
    return export("bell_tower", objs, [{"type": "box", "c": [0, 0, 0.6], "h": [2.8, 2.8, 0.6], "walkable": True}]
                  + [{"type": "cyl", "c": [sx * 2.0, sy * 2.0, 3], "r": 0.25, "h": 2} for sx in (-1, 1) for sy in (-1, 1)])


def bridge_stone():
    reset()
    mb = MB()
    L, W, H = 14.0, 2.4, 2.6  # half length, half width, arch height
    def deck_z(x):
        return H * (1 - (x / L) ** 2) + 0.4
    n = 48
    xs = np.linspace(-L, L, n + 1)
    for i in range(n):
        x0, x1 = xs[i], xs[i + 1]
        z0, z1 = deck_z(x0), deck_z(x1)
        zc = (z0 + z1) / 2
        mb.box(((x0 + x1) / 2, 0, zc - 0.35), ((x1 - x0) / 2 + 0.01, W, 0.4), C["stone"],
               color_fn=lambda V: vary(C["stone_light"] if True else C["stone"], V, 0.1, 2.5))
        for sy in (-1, 1):
            mb.box(((x0 + x1) / 2, sy * (W - 0.12), zc + 0.45), ((x1 - x0) / 2 + 0.01, 0.12, 0.45), C["stone2"],
                   color_fn=lambda V: vary(C["stone"], V, 0.12, 2))
    # arch underside
    def arch(U, Vv):
        x = (U * 2 - 1) * L * 0.62
        z = deck_z(x) - 0.75 - 1.2 * (1 - (x / (L * 0.62)) ** 2) * 0.0
        y = (Vv * 2 - 1) * W
        zz = np.minimum(z, 0.2 + 2.2 * np.sqrt(np.clip(1 - (x / (L * 0.62)) ** 2, 0, 1)))
        return np.stack([x, y, zz], -1)
    mb.grid(arch, 30, 4, lambda U, Vv, P: vary(C["stone2"], P, 0.1, 2), smooth=False)
    for sx in (-1, 1):  # posts with lion-ish finials (simple)
        for sy in (-1, 1):
            mb.box((sx * L * 0.98, sy * (W - 0.12), deck_z(L * 0.98) + 0.7), (0.2, 0.2, 0.7), C["stone_light"])
            mb.sdf_part([sdf.sphere(None, (sx * L * 0.98, sy * (W - 0.12), deck_z(L * 0.98) + 1.55), 0.25)], lambda V: vary(C["stone_light"], V, 0.1, 5), voxel=0.05)
    objs = mb.to_object("bridge_stone")
    # walkable deck described as an arch profile for the game
    return export("bridge_stone", objs, [{"type": "arch", "half_len": L, "half_w": W - 0.25, "height": H + 0.4, "base": 0.4},
                                         {"type": "box", "c": [0, W - 0.12, 2.5], "h": [L, 0.15, 2.5]},
                                         {"type": "box", "c": [0, -(W - 0.12), 2.5], "h": [L, 0.15, 2.5]}])


def bridge_wood():
    reset()
    mb = MB()
    L, W = 10.0, 1.4
    for i in range(int(L * 2 * 3)):
        x = -L + (i + 0.5) / 3
        mb.box((x, 0, 0.0), (0.15, W, 0.06), C["wood"], color_fn=lambda V, i=i: np.tile(C["wood"] * (0.85 + 0.3 * ((i * 7) % 5) / 5), (len(V), 1)))
    for sy in (-1, 1):
        for k in range(11):
            x = -L + k * 2 * L / 10
            mb.cyl((x, sy * W, -2.5), (x, sy * W, 1.0), 0.09, C["wood_dark"], seg=6)
        mb.cyl((-L, sy * W, 0.95), (L, sy * W, 0.95), 0.05, C["rope"], seg=6)
    objs = mb.to_object("bridge_wood")
    return export("bridge_wood", objs, [{"type": "deck", "half_len": L, "half_w": W - 0.1, "z": 0.06},
                                        {"type": "box", "c": [0, W, 0.5], "h": [L, 0.08, 0.6]}, {"type": "box", "c": [0, -W, 0.5], "h": [L, 0.08, 0.6]}])


# ===================================================================================== props
def simple(name, build, colliders, decimate=2400):
    reset()
    mb = MB()
    build(mb)
    objs = mb.to_object(name, decimate=decimate)
    return export(name, objs, colliders)


def p_crate(mb):
    mb.box((0, 0, 0.4), (0.4, 0.4, 0.4), C["wood"], color_fn=lambda V: np.where(
        ((np.abs(np.abs(V[:, 0]) - 0.4) < 0.01) & (np.abs(np.abs(V[:, 1]) - 0.4) < 0.01))[:, None], C["wood_dark"][None], vary(C["wood"] * 1.5, V, 0.1, 5)))
    for z in (0.08, 0.72):
        mb.box((0, 0, z), (0.42, 0.42, 0.05), C["wood_dark"])


def p_barrel(mb):
    prims = [sdf.capsule(None, (0, 0, 0.12), (0, 0, 0.88), 0.36, 0.36), sdf.sphere(None, (0, 0, 0.5), 0.42)]
    mb.sdf_part([sdf.Prim("capsule", None, a=np.array([0, 0, 0.15]), b=np.array([0, 0, 0.85]), ra=0.4, rb=0.4, blend=0.2)],
                lambda V: np.where((np.abs(np.sin(V[:, 2] * 9)) > 0.93)[:, None], C["wood_dark"][None], vary(C["wood"] * 1.4, V, 0.12, 8)), voxel=0.04)


def p_stall(mb):
    mb.box((0, 0, 0.85), (1.4, 0.6, 0.05), C["wood"])
    for sx in (-1.3, 1.3):
        for sy in (-0.5, 0.5):
            mb.cyl((sx, sy, 0), (sx, sy, 0.85), 0.05, C["wood_dark"], seg=6)
        mb.cyl((sx, 0.55, 0), (sx, 0.55, 2.3), 0.05, C["wood_dark"], seg=6)
        mb.cyl((sx, -0.75, 0), (sx, -0.75, 2.0), 0.05, C["wood_dark"], seg=6)
    def canopy(U, Vv):
        x = (U * 2 - 1) * 1.6
        y = 0.7 - Vv * 1.6
        z = 2.35 - Vv * 0.45 + 0.06 * np.sin(U * math.pi * 6) * Vv
        return np.stack([x, y, z], -1)
    mb.grid(canopy, 24, 6, lambda U, Vv, P: np.where((np.sin(U * math.pi * 8) > 0)[:, None], C["cloth_red"][None], C["paper"][None]), smooth=True)
    for i, x in enumerate(np.linspace(-1.1, 1.1, 6)):  # wares: fruit / buns
        col = [C["lantern"], C["gold"], C["paper"], C["tile_green"], C["lantern"], C["paper"]][i]
        mb.sdf_part([sdf.sphere(None, (x, 0.0, 0.98), 0.1), sdf.sphere(None, (x + 0.08, 0.15, 0.97), 0.09), sdf.sphere(None, (x - 0.05, -0.18, 0.97), 0.09)],
                    lambda V, col=col: vary(col, V, 0.1, 9), voxel=0.03)


def p_dummy(mb):
    mb.cyl((0, 0, 0), (0, 0, 1.75), 0.17, C["wood"], seg=12)
    mb.sdf_part([sdf.sphere(None, (0, 0, 1.85), 0.2)], lambda V: vary(C["rope"], V, 0.1, 8), voxel=0.03)
    for z, a in ((1.35, 20), (1.15, -25), (0.6, 0)):
        r = math.radians(a)
        mb.cyl((0, -0.1, z), (math.sin(r) * 0.55, -0.55, z - 0.05), 0.045, C["wood_dark"], seg=6)
    mb.box((0, 0, 0.05), (0.4, 0.4, 0.05), C["wood_dark"])


def p_rack(mb):
    for x in (-0.9, 0.9):
        mb.cyl((x, 0, 0), (x, 0, 1.6), 0.05, C["wood_dark"], seg=6)
    for z in (0.5, 1.4):
        mb.cyl((-0.95, 0, z), (0.95, 0, z), 0.04, C["wood"], seg=6)
    for i, x in enumerate(np.linspace(-0.7, 0.7, 5)):
        mb.cyl((x, -0.08, 0.1), (x + 0.05, -0.08, 1.9), 0.025, C["wood"], seg=5)
        mb.cyl((x + 0.05, -0.08, 1.9), (x + 0.06, -0.08, 2.15), 0.04, C["metal"] if False else srgb("#b9bcc2"), seg=5, r2=0.0, mat="metal")


def p_stone_lantern(mb):
    mb.box((0, 0, 0.15), (0.35, 0.35, 0.15), C["stone"])
    mb.cyl((0, 0, 0.3), (0, 0, 1.1), 0.12, C["stone"], seg=8)
    mb.box((0, 0, 1.25), (0.3, 0.3, 0.18), C["stone_light"])
    mb.box((0, 0, 1.25), (0.18, 0.31, 0.1), srgb("#ffd08a") * 1.2, mat="glow")
    roof(mb, 0, 0, 1.45, 0.3, 0.3, over=0.18, h=0.35, up=0.1, tile=C["stone2"], tile2=C["stone2"], nu=12, nv=4)


def p_fence(mb):
    for x in (-1.5, 0, 1.5):
        mb.cyl((x, 0, 0), (x, 0, 1.1), 0.06, C["wood_dark"], seg=6)
    for z in (0.45, 0.95):
        mb.box((0, 0, z), (1.55, 0.03, 0.06), C["wood"])


def p_cart(mb):
    mb.box((0, 0, 0.75), (1.0, 0.6, 0.06), C["wood"])
    for sy in (-0.6, 0.6):
        mb.box((0, sy, 0.95), (1.0, 0.04, 0.2), C["wood"])
    for sy in (-0.7, 0.7):
        mb.sdf_part([sdf.torus(None, (0.2, sy, 0.45), 0.42, 0.05, rot=(90, 0, 0))], lambda V: vary(C["wood_dark"], V, 0.1, 6), voxel=0.03)
        mb.cyl((0.2, sy, 0.45), (0.2, sy * 0.5, 0.45), 0.06, C["wood_dark"], seg=6)
    for sx in (1.0, 1.0):
        mb.cyl((1.0, -0.4, 0.75), (2.2, -0.4, 0.55), 0.04, C["wood"], seg=6)
        mb.cyl((1.0, 0.4, 0.75), (2.2, 0.4, 0.55), 0.04, C["wood"], seg=6)
    mb.sdf_part([sdf.sphere(None, (-0.4 + i * 0.35, (i % 2) * 0.2 - 0.1, 0.95), 0.22) for i in range(4)], lambda V: vary(C["straw"], V, 0.12, 6), voxel=0.04)


def p_well(mb):
    mb.cyl((0, 0, 0), (0, 0, 0.85), 0.9, C["stone"], seg=16, r2=0.9)
    mb.cyl((0, 0, 0.84), (0, 0, 0.86), 0.7, srgb("#1d3036"), seg=16)
    for sx in (-0.85, 0.85):
        mb.cyl((sx, 0, 0.8), (sx, 0, 2.3), 0.07, C["wood"], seg=6)
    mb.cyl((-0.9, 0, 2.1), (0.9, 0, 2.1), 0.06, C["wood_dark"], seg=6)
    roof(mb, 0, 0, 2.3, 0.9, 0.6, over=0.35, h=0.7, up=0.25, tile=C["tile"], nu=20, nv=5, hip=False)


def p_pots(mb):
    for i, (x, y, s) in enumerate(((0, 0, 1.0), (0.55, 0.15, 0.8), (-0.4, 0.4, 0.65))):
        mb.sdf_part([sdf.Prim("ellipsoid", None, c=np.array([x, y, 0.35 * s]), r=np.array([0.3, 0.3, 0.36]) * s, rot=np.eye(3), blend=0.05),
                     sdf.Prim("capsule", None, a=np.array([x, y, 0.55 * s]), b=np.array([x, y, 0.78 * s]), ra=0.14 * s, rb=0.16 * s, blend=0.05)],
                    lambda V, i=i: vary([C["tile2"], C["red_dark"], C["straw"]][i] * 1.3, V, 0.08, 7), voxel=0.03, mat="glossy")


def p_tent(mb):
    def cone(U, Vv):
        ang = U * 2 * math.pi
        r = 2.6 * (1 - Vv) + 0.08
        z = Vv * 3.2 + 0.15 * np.sin(ang * 6) * (1 - Vv) * 0.4
        return np.stack([np.cos(ang) * r, np.sin(ang) * r, z], -1)
    mb.grid(cone, 32, 6, lambda U, Vv, P: np.where((np.sin(U * math.pi * 12) > 0.6)[:, None], srgb("#6b4a2a")[None], vary(srgb("#8a6a44"), P, 0.12, 2)), smooth=False)
    mb.cyl((0, 0, 3.0), (0, 0, 3.8), 0.06, C["wood_dark"], seg=6)
    mb.box((0, -0.05, 3.9), (0.4, 0.01, 0.25), C["cloth_red"])


def p_palisade(mb):
    for i in range(10):
        x = -2.7 + i * 0.6
        h = 3.0 + 0.3 * math.sin(i * 2.3)
        mb.cyl((x, 0, 0), (x, 0, h), 0.27, C["wood"], seg=7)
        mb.cyl((x, 0, h), (x, 0, h + 0.45), 0.27, C["wood"], seg=7, r2=0.02)
    mb.box((0, -0.3, 2.0), (3.0, 0.05, 0.12), C["rope"])


def p_watchtower(mb):
    for sx in (-1, 1):
        for sy in (-1, 1):
            mb.cyl((sx * 1.3, sy * 1.3, 0), (sx * 1.0, sy * 1.0, 6.0), 0.14, C["wood"], seg=6)
    mb.box((0, 0, 6.0), (1.5, 1.5, 0.1), C["wood"])
    for sx, sy, hx, hy in ((0, -1.45, 1.5, 0.05), (0, 1.45, 1.5, 0.05), (-1.45, 0, 0.05, 1.5), (1.45, 0, 0.05, 1.5)):
        mb.box((sx, sy, 6.55), (hx, hy, 0.45), C["wood_dark"])
    def cone(U, Vv):
        ang = U * 2 * math.pi + math.pi / 4
        r = 2.4 * (1 - Vv)
        return np.stack([np.cos(ang) * r, np.sin(ang) * r, 8.0 + Vv * 1.8], -1)
    mb.grid(cone, 4, 3, lambda U, Vv, P: vary(C["straw"], P, 0.1, 3), smooth=False)
    for sx in (-1, 1):
        for sy in (-1, 1):
            mb.cyl((sx * 1.4, sy * 1.4, 6.0), (sx * 1.4, sy * 1.4, 8.0), 0.08, C["wood"], seg=5)


def p_campfire(mb):
    for i in range(8):
        a = i / 8 * 2 * math.pi
        mb.sdf_part([sdf.sphere(None, (math.cos(a) * 0.6, math.sin(a) * 0.6, 0.1), 0.17)], lambda V: vary(C["stone"], V, 0.1, 6), voxel=0.05)
    for i in range(5):
        a = i / 5 * 2 * math.pi
        mb.cyl((math.cos(a) * 0.4, math.sin(a) * 0.4, 0.05), (0, 0, 0.55), 0.06, C["wood_dark"], seg=5)
    mb.sdf_part([sdf.capsule(None, (0, 0, 0.1), (0, 0, 0.8), 0.25, 0.02)], lambda V: np.tile(srgb("#ff8a2a") * 2, (len(V), 1)), voxel=0.04, mat="glow")


def p_shrine(mb):
    """Small roadside shrine (health upgrade altar)."""
    mb.box((0, 0, 0.3), (0.9, 0.7, 0.3), C["stone"])
    mb.box((0, 0.1, 1.0), (0.6, 0.45, 0.45), C["red"])
    roof(mb, 0, 0.1, 1.45, 0.6, 0.45, over=0.35, h=0.6, up=0.3, tile=C["tile_gold"], tile2=C["tile_gold2"], nu=16, nv=5)
    mb.sdf_part([sdf.ellipsoid(None, (0, -0.4, 0.95), (0.16, 0.16, 0.22))], lambda V: np.tile(srgb("#7fe0b0") * 1.6, (len(V), 1)), voxel=0.025, mat="glow")


def p_relic_bell(mb):
    """The Lotus Bell relic (mission objective)."""
    mb.sdf_part([sdf.capsule(None, (0, 0, 1.1), (0, 0, 0.25), 0.18, 0.4)], lambda V: vary(srgb("#d9a832"), V, 0.1, 8), voxel=0.025, mat="metal")
    mb.sdf_part([sdf.torus(None, (0, 0, 0.3), 0.4, 0.04)], lambda V: np.tile(srgb("#3fbf8a") * 1.5, (len(V), 1)), voxel=0.02, mat="glow")


def p_collectible(mb):
    """Jade Lotus token - spins in game."""
    prims = []
    for i in range(8):
        a = i / 8 * 2 * math.pi
        prims.append(sdf.ellipsoid(None, (math.cos(a) * 0.14, math.sin(a) * 0.14, 0.05), (0.14, 0.06, 0.04), rot=(0, 0, math.degrees(a)), blend=0.02))
    prims.append(sdf.sphere(None, (0, 0, 0.08), 0.09))
    mb.sdf_part(prims, lambda V: np.tile(srgb("#46d49a") * 1.4, (len(V), 1)), voxel=0.012, mat="glow")


def p_dumpling(mb):
    """Steamer basket of buns - health pickup."""
    mb.cyl((0, 0, 0), (0, 0, 0.16), 0.3, C["straw"], seg=16)
    for i in range(3):
        a = i / 3 * 2 * math.pi
        mb.sdf_part([sdf.ellipsoid(None, (math.cos(a) * 0.13, math.sin(a) * 0.13, 0.2), (0.11, 0.11, 0.08))], lambda V: vary(srgb("#f6ecd6"), V, 0.05, 9), voxel=0.015)


def p_scroll(mb):
    mb.cyl((-0.25, 0, 0.1), (0.25, 0, 0.1), 0.07, C["paper"], seg=10)
    mb.cyl((-0.3, 0, 0.1), (-0.25, 0, 0.1), 0.03, C["red"], seg=6)
    mb.cyl((0.25, 0, 0.1), (0.3, 0, 0.1), 0.03, C["red"], seg=6)


# ===================================================================================== nature (SDF + noise)
def tree(kind="round", seed=0):
    rng = np.random.default_rng(seed)
    reset()
    mb = MB()
    trunk_col = srgb("#5b4030") if kind != "birch" else srgb("#cfc7b8")
    h = {"round": 6.0, "pine": 9.0, "blossom": 5.5, "willow": 6.5}[kind]
    # curvy trunk via chained capsules
    pts = [np.array([0, 0, -0.3])]
    for i in range(5):
        p = pts[-1] + np.array([rng.normal(0, 0.25), rng.normal(0, 0.25), h * 0.13])
        pts.append(p)
    prims = [sdf.capsule(None, pts[i], pts[i + 1], 0.32 * (1 - i * 0.14), 0.32 * (1 - (i + 1) * 0.14), blend=0.1) for i in range(5)]
    # roots
    for k in range(4):
        a = k / 4 * 2 * math.pi + rng.uniform(0, 1)
        prims.append(sdf.capsule(None, (0, 0, 0.3), (math.cos(a) * 0.9, math.sin(a) * 0.9, -0.2), 0.18, 0.05, blend=0.12))
    branch_tips = []
    if kind in ("round", "blossom", "willow"):
        for k in range(5):
            a = k / 5 * 2 * math.pi + rng.uniform(0, 0.8)
            base = pts[3 + k % 2]
            tip = base + np.array([math.cos(a) * h * 0.3, math.sin(a) * h * 0.3, h * rng.uniform(0.12, 0.25)])
            prims.append(sdf.capsule(None, base, tip, 0.14, 0.05, blend=0.08))
            branch_tips.append(tip)
    mb.sdf_part(prims, lambda V: np.where((noise3(V, 6, seed) > 0.4)[:, None], trunk_col[None] * 0.7, vary(trunk_col, V, 0.15, 8)), voxel=0.06)
    leaves = []
    if kind == "pine":
        for i in range(6):
            z = h * (0.35 + i * 0.11)
            r = 2.6 * (1 - i * 0.14)
            leaves.append(sdf.ellipsoid(None, (rng.normal(0, 0.15), rng.normal(0, 0.15), z), (r, r, 0.55), blend=0.25))
        leaf_col = srgb("#2f5a3a")
    else:
        tips = branch_tips + [pts[-1]]
        for t in tips:
            for _ in range(7):
                leaves.append(sdf.sphere(None, t + rng.normal(0, 0.75, 3) * np.array([1, 1, 0.6]) + np.array([0, 0, 0.25]),
                                         rng.uniform(0.55, 1.0), blend=0.28))
        leaf_col = {"round": srgb("#4f8a3c"), "blossom": srgb("#f2a6c4"), "willow": srgb("#6f9a48")}[kind]
    def lc(V):
        n = noise3(V, 1.2, seed + 3)
        top = np.clip((V[:, 2] - h * 0.5) / (h * 0.6), 0, 1)
        c = leaf_col[None] * (0.75 + 0.35 * top[:, None] + 0.12 * n[:, None])
        if kind == "blossom":
            c = np.where((noise3(V, 4, seed) > 0.9)[:, None], srgb("#fbe3ee")[None], c)
        return np.clip(c, 0, 1)
    mb.sdf_part(leaves, lc, voxel=0.22, mat="foliage")
    objs = mb.to_object(f"tree_{kind}{seed}", decimate=None)
    for o in objs:  # foliage decimation keeps the blobby silhouette
        tgt = 2600 if "Foliage" in o.data.materials[0].name else 1400
        if len(o.data.polygons) > tgt:
            d = o.modifiers.new("Dec", "DECIMATE")
            d.ratio = tgt / len(o.data.polygons)
            dg = bpy.context.evaluated_depsgraph_get()
            nm = bpy.data.meshes.new_from_object(o.evaluated_get(dg))
            o.modifiers.clear()
            o.data = nm
    objs += make_lod(objs, 0.14)
    return export(f"tree_{kind}{seed}", objs, [{"type": "cyl", "c": [0, 0, 1.5], "r": 0.45, "h": 1.5}])


def make_lod(objs, ratio):
    """LOD1 copies (blender-game-optimization make_lods equivalent, collapse ratio)."""
    lods = []
    for o in objs:
        c = o.copy()
        c.data = o.data.copy()
        c.name = o.name + "_LOD1"
        bpy.context.scene.collection.objects.link(c)
        d = c.modifiers.new("Dec", "DECIMATE")
        d.ratio = ratio
        dg = bpy.context.evaluated_depsgraph_get()
        nm = bpy.data.meshes.new_from_object(c.evaluated_get(dg))
        c.modifiers.clear()
        c.data = nm
        lods.append(c)
    return lods


def bamboo(seed=0):
    rng = np.random.default_rng(seed)
    reset()
    mb = MB()
    for k in range(9):
        x, y = rng.normal(0, 0.7, 2)
        h = rng.uniform(7, 11)
        lean = rng.normal(0, 0.06, 2)
        seg = 8
        for i in range(seg):
            a = np.array([x + lean[0] * i * h / seg, y + lean[1] * i * h / seg, i * h / seg])
            b = np.array([x + lean[0] * (i + 1) * h / seg, y + lean[1] * (i + 1) * h / seg, (i + 1) * h / seg])
            col = srgb("#7aa83a") * (0.85 + 0.15 * (i % 2))
            mb.cyl(a, b - (b - a) * 0.04, 0.07, col, seg=7, cap=False)
            mb.cyl(b - (b - a) * 0.04, b, 0.082, srgb("#5a7a2a"), seg=7, cap=False)
        top = np.array([x + lean[0] * h, y + lean[1] * h, h])
        for j in range(7):  # leaf clusters (flat blades)
            c = top + np.array([rng.normal(0, 0.6), rng.normal(0, 0.6), -rng.uniform(0.3, 3.5)])
            for q in range(5):
                a = rng.uniform(0, 2 * math.pi)
                d = np.array([math.cos(a), math.sin(a), -0.35])
                p0 = c
                p1 = c + d * 0.9
                w = np.array([-math.sin(a), math.cos(a), 0]) * 0.09
                V = np.array([p0, p0 + d * 0.45 + w, p1, p0 + d * 0.45 - w])
                mb.tri_mesh(V, [(0, 1, 2), (0, 2, 3), (0, 2, 1), (0, 3, 2)], srgb("#6aa040") * rng.uniform(0.8, 1.1), mat="foliage")
    objs = mb.to_object(f"bamboo{seed}")
    objs += make_lod(objs, 0.3)
    return export(f"bamboo{seed}", objs, [{"type": "cyl", "c": [0, 0, 1.5], "r": 1.1, "h": 1.5}])


def rock(seed=0, size=1.0):
    rng = np.random.default_rng(seed)
    reset()
    mb = MB()
    prims = [sdf.ellipsoid(None, rng.normal(0, 0.25, 3) * size + np.array([0, 0, 0.3 * size]), np.abs(rng.normal(1.0, 0.25, 3)) * size,
                           rot=tuple(rng.uniform(0, 40, 3)), blend=0.3 * size) for _ in range(4)]
    def cf(V):
        up = np.clip((V[:, 2] - 0.6 * size) / (0.5 * size), 0, 1)
        c = vary(C["stone"], V, 0.15, 2.5 / size, seed)
        moss = (noise3(V, 1.6 / size, seed) * 0.5 + up) > 0.75
        return np.where(moss[:, None], srgb("#5a7a3a")[None] * (0.9 + 0.1 * up[:, None]), c)
    mb.sdf_part(prims, cf, voxel=0.08 * size)
    objs = mb.to_object(f"rock{seed}", decimate=900)
    objs += make_lod(objs, 0.25)
    return export(f"rock{seed}", objs, [{"type": "cyl", "c": [0, 0, 0.6 * size], "r": 1.0 * size, "h": 0.8 * size}])


def karst(seed=0):
    """Tall limestone peak with vegetation on ledges (unit height 1 -> scaled in game). Built at 60 m."""
    rng = np.random.default_rng(seed)
    reset()
    mb = MB()
    H = 60.0
    prims = []
    base_r = rng.uniform(11, 15)
    for i in range(10):
        t = i / 9
        r = base_r * (1 - 0.45 * t ** 0.7) * rng.uniform(0.8, 1.15)
        c = np.array([rng.normal(0, 3.0) * t, rng.normal(0, 3.0) * t, H * (0.04 + 0.84 * t)])
        prims.append(sdf.ellipsoid(None, c, (r, r * rng.uniform(0.75, 1.1), H * 0.11), blend=5.0))
    prims.append(sdf.sphere(None, (rng.normal(0, 2), rng.normal(0, 2), H * 0.88), base_r * 0.42, blend=6.0))
    v, f = sdf.polygonize(prims, voxel=1.0, pad=2)
    # vertical striations + noise displacement along normals (approx: radial in XY)
    rr = np.linalg.norm(v[:, :2], axis=1, keepdims=True) + 1e-6
    radial = np.concatenate([v[:, :2] / rr, np.zeros((len(v), 1))], 1)
    ang = np.arctan2(v[:, 1], v[:, 0])
    disp = 1.1 * np.sin(ang * 23 + noise3(v, 0.05, seed) * 3) + 1.4 * noise3(v, 0.08, seed)
    v = v + radial * disp[:, None]
    up = np.zeros(len(v))
    # vegetation where the surface faces up: estimate normals from faces
    fn = np.cross(v[f[:, 1]] - v[f[:, 0]], v[f[:, 2]] - v[f[:, 0]])
    fn /= np.linalg.norm(fn, axis=1, keepdims=True) + 1e-9
    vn = np.zeros_like(v)
    for k in range(3):
        np.add.at(vn, f[:, k], fn)
    vn /= np.linalg.norm(vn, axis=1, keepdims=True) + 1e-9
    green = np.clip((vn[:, 2] - 0.35) / 0.3, 0, 1) + np.clip((v[:, 2] - H * 0.82) / 6, 0, 1)
    green = np.clip(green + 0.25 * noise3(v, 0.15, seed), 0, 1)
    rockc = vary(srgb("#8d8f86"), v, 0.15, 0.07, seed) * (0.8 + 0.2 * np.clip(np.sin(ang * 23)[:, None], -1, 1))
    streak = np.clip(noise3(v * np.array([0.3, 0.3, 0.04]), 1, seed + 5), 0, 1)[:, None] * 0.25
    rockc = rockc * (1 - streak)
    col = rockc * (1 - green[:, None]) + srgb("#3f6a35")[None] * (0.8 + 0.3 * noise3(v, 0.2, seed)[:, None]) * green[:, None]
    mb.tri_mesh(v, f, np.clip(col, 0, 1), smooth=True)
    objs = mb.to_object(f"karst{seed}", decimate=5000)
    objs += make_lod(objs, 0.2)
    return export(f"karst{seed}", objs, None)


def grass_tuft(seed=0):
    rng = np.random.default_rng(seed)
    reset()
    mb = MB()
    for k in range(14):
        a = rng.uniform(0, 2 * math.pi)
        r = rng.uniform(0, 0.25)
        base = np.array([math.cos(a) * r, math.sin(a) * r, 0])
        lean = np.array([rng.normal(0, 0.15), rng.normal(0, 0.15), 0])
        h = rng.uniform(0.35, 0.7)
        w = np.array([-math.sin(a), math.cos(a), 0]) * 0.035
        V = np.array([base - w, base + w, base + lean * 0.5 + np.array([0, 0, h * 0.55]) + w * 0.6, base + lean + np.array([0, 0, h])])
        col = np.array([srgb("#3d6a2a"), srgb("#3d6a2a"), srgb("#6f9a3a"), srgb("#a8c45a")])
        mb.tri_mesh(V, [(0, 1, 2), (0, 2, 3), (1, 0, 2), (0, 3, 2)], col, mat="foliage", smooth=True)
    if seed % 2 == 0:  # some tufts carry small flowers
        for k in range(3):
            p = np.array([rng.normal(0, 0.15), rng.normal(0, 0.15), rng.uniform(0.35, 0.55)])
            mb.sdf_part([sdf.sphere(None, p, 0.045)], lambda V: np.tile([srgb("#f0e070"), srgb("#e8a0c0"), srgb("#ffffff")][k % 3], (len(V), 1)), voxel=0.02, mat="foliage")
    objs = mb.to_object(f"grass{seed}")
    return export(f"grass{seed}", objs, None)


def waterfall_rocks():
    return rock(9, 3.0)


ASSETS = {
    "house_0": lambda: house(0), "house_1": lambda: house(1), "house_2": lambda: house(2),
    "temple_hall": temple_hall, "pagoda": pagoda, "gate": gate, "pavilion": pavilion, "bell_tower": bell_tower,
    "bridge_stone": bridge_stone, "bridge_wood": bridge_wood,
    "crate": lambda: simple("crate", p_crate, [{"type": "box", "c": [0, 0, 0.4], "h": [0.42, 0.42, 0.4]}]),
    "barrel": lambda: simple("barrel", p_barrel, [{"type": "cyl", "c": [0, 0, 0.5], "r": 0.42, "h": 0.5}]),
    "stall": lambda: simple("stall", p_stall, [{"type": "box", "c": [0, 0, 0.6], "h": [1.45, 0.65, 0.6]}]),
    "dummy": lambda: simple("dummy", p_dummy, [{"type": "cyl", "c": [0, 0, 1], "r": 0.3, "h": 1}]),
    "rack": lambda: simple("rack", p_rack, [{"type": "box", "c": [0, 0, 0.8], "h": [0.95, 0.15, 0.8]}]),
    "stone_lantern": lambda: simple("stone_lantern", p_stone_lantern, [{"type": "cyl", "c": [0, 0, 0.8], "r": 0.35, "h": 0.8}]),
    "fence": lambda: simple("fence", p_fence, [{"type": "box", "c": [0, 0, 0.55], "h": [1.55, 0.08, 0.55]}]),
    "cart": lambda: simple("cart", p_cart, [{"type": "box", "c": [0.4, 0, 0.6], "h": [1.6, 0.75, 0.6]}]),
    "well": lambda: simple("well", p_well, [{"type": "cyl", "c": [0, 0, 0.5], "r": 0.95, "h": 0.5}]),
    "pots": lambda: simple("pots", p_pots, [{"type": "cyl", "c": [0, 0, 0.4], "r": 0.7, "h": 0.4}]),
    "tent": lambda: simple("tent", p_tent, [{"type": "cyl", "c": [0, 0, 1.5], "r": 2.3, "h": 1.5}]),
    "palisade": lambda: simple("palisade", p_palisade, [{"type": "box", "c": [0, 0, 1.6], "h": [3.0, 0.3, 1.6]}]),
    "watchtower": lambda: simple("watchtower", p_watchtower, [{"type": "cyl", "c": [0, 0, 3], "r": 1.6, "h": 3}]),
    "campfire": lambda: simple("campfire", p_campfire, [{"type": "cyl", "c": [0, 0, 0.3], "r": 0.7, "h": 0.3}]),
    "shrine": lambda: simple("shrine", p_shrine, [{"type": "box", "c": [0, 0, 0.9], "h": [0.9, 0.7, 0.9]}]),
    "relic_bell": lambda: simple("relic_bell", p_relic_bell, []),
    "collectible": lambda: simple("collectible", p_collectible, []),
    "dumpling": lambda: simple("dumpling", p_dumpling, []),
    "scroll": lambda: simple("scroll", p_scroll, []),
    "tree_round0": lambda: tree("round", 0), "tree_round1": lambda: tree("round", 1),
    "tree_pine0": lambda: tree("pine", 0), "tree_pine1": lambda: tree("pine", 1),
    "tree_blossom0": lambda: tree("blossom", 0), "tree_blossom1": lambda: tree("blossom", 1),
    "tree_willow0": lambda: tree("willow", 0),
    "bamboo0": lambda: bamboo(0), "bamboo1": lambda: bamboo(1),
    "rock0": lambda: rock(0), "rock1": lambda: rock(1, 1.6), "rock2": lambda: rock(2, 0.7),
    "karst0": lambda: karst(0), "karst1": lambda: karst(1), "karst2": lambda: karst(2),
    "grass0": lambda: grass_tuft(0), "grass1": lambda: grass_tuft(1), "grass2": lambda: grass_tuft(2),
}


if __name__ == "__main__":
    names = sys.argv[1:] or list(ASSETS)
    cpath = os.path.join(OUT, "colliders.json")
    if os.path.exists(cpath):
        COLLIDERS.update(json.load(open(cpath)))
    total = 0
    for n in names:
        total += ASSETS[n]() or 0
    os.makedirs(OUT, exist_ok=True)
    with open(cpath, "w") as f:
        json.dump(COLLIDERS, f, indent=1)
    print("@@ENV_TOTAL@@ tris", total)
