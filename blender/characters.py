"""Original character designs for Bamboo Fist: Legend of the Misty Valley.

Every design here is original to this project (names, costumes, colour schemes, silhouettes).
Each spec returns proportions, SDF primitives, colour paint layers, and separate parts (eyes, props).
"""
from __future__ import annotations

import numpy as np

from rig import V, joints, body_prims, ray_surface
from sdf import Paint, capsule, ellipsoid, sphere, torus, box, srgb

# ------------------------------------------------------------------------------------- helpers

def region(fn):
    """Wrap a numpy predicate verts->float mask."""
    return fn


def eyes(prims, J, P, iris="#3d7a3a", sclera="#f4f1e8", size=1.0, lid=None, pupil="#0b0b0e"):
    """Build cartoon eyes placed onto the head surface. Returns list of (bone, prim, color, material)."""
    parts = []
    hc = J["head_c"]
    for s, sx in (("L", 1), ("R", -1)):
        ep = P["eye_pos"] * V(sx, 1, 1) + hc
        # ray from head centre through the eye position to find the skin surface
        d = ep - hc
        surf = ray_surface(prims, hc, d, max_d=0.6)
        nrm = d / np.linalg.norm(d)
        r = P.get("eye_r", 0.04) * size
        c = surf - nrm * r * P.get("eye_sink", 0.45)
        front = V(0, -1, 0) * 0.75 + nrm * 0.25
        front /= np.linalg.norm(front)
        look = c + front * r * 0.92
        parts.append((f"eye.{s}", sphere(None, c, r), srgb(sclera), "eye"))
        parts.append((f"eye.{s}", ellipsoid(None, look - front * r * 0.14, V(r * 0.62, r * 0.25, r * 0.62)), srgb(iris), "eye"))
        parts.append((f"eye.{s}", ellipsoid(None, look - front * r * 0.06, V(r * 0.34, r * 0.22, r * 0.36)), srgb(pupil), "eye"))
        hl = look + V(sx * -0.25, 0, 0.45) * r * 0.9 + front * r * 0.08
        parts.append((f"eye.{s}", sphere(None, hl, r * 0.16), np.array([3.0, 3.0, 3.0]), "eyeglow"))
    return parts


def zone(lo=None, hi=None, ymin=None, ymax=None, xabs_min=None, xabs_max=None, soft=0.015):
    """Smooth box-ish mask on vertex coordinates (world, rest pose)."""
    def f(v):
        m = np.ones(v.shape[0])
        def s(x):
            return np.clip(x / soft * 0.5 + 0.5, 0, 1)
        if lo is not None:
            m *= s(v[:, 2] - lo)
        if hi is not None:
            m *= s(hi - v[:, 2])
        if ymin is not None:
            m *= s(v[:, 1] - ymin)
        if ymax is not None:
            m *= s(ymax - v[:, 1])
        if xabs_min is not None:
            m *= s(np.abs(v[:, 0]) - xabs_min)
        if xabs_max is not None:
            m *= s(xabs_max - np.abs(v[:, 0]))
        return m
    return f


class Everywhere:
    """Prim stand-in whose distance is -inf (paint everywhere, masked by `where`)."""
    def dist(self, v):
        return np.full(v.shape[0], -1.0)


ALL = Everywhere()


def mirror_pair(fn):
    out = []
    for sx in (1, -1):
        out += fn(sx, "L" if sx == 1 else "R")
    return out


# ===================================================================================== BAO (hero)

def bao():
    P = dict(hip_z=0.60, hip_w=0.125, thigh=0.27, ankle_h=0.08, foot_len=0.16, pelvis_len=0.12, spine_len=0.17,
             chest_len=0.18, neck_len=0.06, head_r=0.235, shoulder_w=0.28, shoulder_drop=0.06, upper_arm=0.25,
             forearm=0.22, hand=0.12, arm_angle=42, belly_r=0.30, chest_r=V(0.27, 0.21, 0.2), neck_r=0.125,
             arm_r=V(0.1, 0.085, 0.07), hand_r=V(0.072, 0.065, 0.058), leg_r=V(0.135, 0.1, 0.082),
             foot_r=V(0.08, 0.115, 0.06), eye_pos=V(0.088, -0.19, 0.03), eye_r=0.039, brow_pos=V(0.09, -0.18, 0.105),
             ear_pos=V(0.165, 0.01, 0.17), ear_len=0.08, tail_len=0.06, neck_fwd=0.02, belly_s=V(1.0, 1.05, 1.0), eye_sink=0.3)
    J = joints(P)
    pr = body_prims(P, J)
    hc = J["head_c"]
    # --- head (big, round, soft) ---
    pr.append(ellipsoid("head", hc, V(0.24, 0.215, 0.215), blend=0.06))
    for sx in (1, -1):
        pr.append(ellipsoid("head", hc + V(0.115 * sx, -0.095, -0.075), V(0.1, 0.085, 0.08), blend=0.05))  # cheeks
        pr.append(ellipsoid(f"ear.{'L' if sx == 1 else 'R'}", hc + V(0.17 * sx, 0.02, 0.185), V(0.075, 0.034, 0.07),
                            rot=(0, -25 * sx, 0), blend=0.035))
        pr.append(ellipsoid(f"brow.{'L' if sx == 1 else 'R'}", hc + V(0.085 * sx, -0.175, 0.095), V(0.045, 0.02, 0.016),
                            rot=(0, 12 * sx, 0), blend=0.02))
    pr.append(ellipsoid("head", hc + V(0, -0.175, -0.07), V(0.105, 0.075, 0.07), blend=0.04))  # muzzle
    pr.append(ellipsoid("jaw", hc + V(0, -0.15, -0.125), V(0.085, 0.07, 0.05), blend=0.035))  # chin
    pr.append(ellipsoid("head", hc + V(0, -0.248, -0.04), V(0.045, 0.028, 0.026), blend=0.012))  # nose
    pr.append(capsule("head", hc + V(-0.055, -0.232, -0.098), hc + V(0.055, -0.232, -0.098), 0.009, blend=0.012, negative=True))
    # --- costume geometry ---
    pr.append(torus("hips", J["spine"] + V(0, -0.02, -0.07), 0.262, 0.04, rot=(8, 0, 0), squash=1.3, blend=0.02))  # sash
    pr.append(ellipsoid("hips", J["spine"] + V(0.16, -0.205, -0.16), V(0.045, 0.014, 0.1), rot=(0, -12, 0), blend=0.012))  # sash tail
    pr.append(ellipsoid("hips", J["spine"] + V(0.11, -0.225, -0.2), V(0.04, 0.014, 0.09), rot=(0, 8, 0), blend=0.012))
    pr.append(torus("head", hc + V(0, 0.0, 0.07), 0.218, 0.022, rot=(-14, 0, 0), squash=1.4, blend=0.015))  # headband
    pr.append(ellipsoid("head", hc + V(0.02, 0.24, 0.04), V(0.035, 0.02, 0.07), rot=(10, 0, 20), blend=0.01))  # headband knot tail
    for sd in ("L", "R"):  # cloth wraps on forearms and shins (slight bulge)
        el, wr = J[f"elbow.{sd}"], J[f"wrist.{sd}"]
        pr.append(capsule(f"forearm.{sd}", el + (wr - el) * 0.45, wr + (wr - el) * 0.05, 0.081, 0.074, blend=0.012))
        kn, an = J[f"knee.{sd}"], J[f"ankle.{sd}"]
        pr.append(capsule(f"shin.{sd}", kn + (an - kn) * 0.15, kn + (an - kn) * 0.55, 0.112, 0.1, blend=0.02))  # pant cuff
    pr.append(torus("chest", J["neck"] + V(0, -0.03, -0.03), 0.15, 0.016, rot=(-22, 0, 0), blend=0.01))  # jade bead string

    WHITE, BLACK = srgb("#efece3"), srgb("#17161a")
    VEST, TRIM = srgb("#9e1f1a"), srgb("#e0a83a")
    PANTS, CUFF = srgb("#2c3f73"), srgb("#1f2b52")
    SASH, WRAP, BAND, JADE = srgb("#d8582a"), srgb("#e8dcc0"), srgb("#5fa9d6"), srgb("#3fae7a")
    L = []
    torso = lambda v: np.clip((0.33 - np.abs(v[:, 0])) / 0.02, 0, 1)  # excludes hanging arms/hands
    # panda markings
    L.append(Paint(ALL, BLACK, where=zone(hi=J["spine"][2] - 0.05)))  # legs & lower body black
    L.append(Paint(ALL, BLACK, where=lambda v: np.clip((np.abs(v[:, 0]) - 0.2) / 0.03, 0, 1) * zone(lo=0.45)(v)))  # arms
    L.append(Paint(ALL, BLACK, where=lambda v: zone(lo=J["chest"][2] + 0.1, hi=J["neck"][2] + 0.03)(v) * np.clip((v[:, 1] + 0.02) / 0.03, 0, 1)))  # shoulder band (back)
    for sx in (1, -1):
        L.append(Paint(ellipsoid(None, hc + V(0.1 * sx, -0.19, 0.012), V(0.082, 0.1, 0.098), rot=(0, 32 * sx, 0)), BLACK, soft=0.018))
        L.append(Paint(ellipsoid(None, hc + V(0.17 * sx, 0.02, 0.185), V(0.09, 0.06, 0.085)), BLACK, soft=0.012))
    L.append(Paint(ellipsoid(None, hc + V(0, -0.248, -0.04), V(0.05, 0.04, 0.032)), BLACK, soft=0.01))
    L.append(Paint(capsule(None, hc + V(-0.06, -0.232, -0.098), hc + V(0.06, -0.232, -0.098), 0.014), srgb("#3a1514"), soft=0.008))
    # trousers (torso/leg only)
    L.append(Paint(ALL, PANTS, where=lambda v: zone(lo=J["knee.L"][2] - 0.1, hi=J["spine"][2] - 0.04)(v) * torso(v)))
    L.append(Paint(ALL, CUFF, where=lambda v: zone(lo=J["knee.L"][2] - 0.13, hi=J["knee.L"][2] - 0.06)(v) * torso(v)))
    L.append(Paint(ALL, WRAP, where=lambda v: zone(lo=J["ankle.L"][2] + 0.05, hi=J["knee.L"][2] - 0.13)(v) * torso(v)))
    # sash
    L.append(Paint(ALL, SASH, where=lambda v: zone(lo=J["spine"][2] - 0.115, hi=J["spine"][2] - 0.025)(v) * torso(v)))
    L.append(Paint(ellipsoid(None, J["spine"] + V(0.14, -0.215, -0.18), V(0.07, 0.04, 0.14)), SASH, soft=0.012))
    # short open vest (shoulders, back, sides) - leaves the white belly showing
    zc = J["chest"][2]
    half_open = lambda v: 0.12 + np.clip(zc + 0.05 - v[:, 2], 0, 1) * 0.9  # opening widens over the belly
    open_front = lambda v: np.clip((half_open(v) - np.abs(v[:, 0])) / 0.02, 0, 1) * np.clip((-v[:, 1] + 0.02) / 0.03, 0, 1)
    vzone = lambda v: zone(lo=J["spine"][2] - 0.03, hi=J["neck"][2] + 0.01)(v) * torso(v)
    vest = lambda v: vzone(v) * (1 - open_front(v))
    trim = lambda v: vzone(v) * np.clip(1 - np.abs(np.abs(v[:, 0]) - half_open(v) - 0.012) / 0.014, 0, 1) * np.clip((-v[:, 1] + 0.02) / 0.03, 0, 1)
    L.append(Paint(ALL, VEST, where=vest))
    L.append(Paint(ALL, TRIM, where=lambda v: np.clip(trim(v), 0, 1)))
    # forearm wraps
    for sd in ("L", "R"):
        el, wr = J[f"elbow.{sd}"], J[f"wrist.{sd}"]
        L.append(Paint(capsule(None, el + (wr - el) * 0.5, wr - (wr - el) * 0.08, 0.09), WRAP, soft=0.008))
    L.append(Paint(torus(None, hc + V(0, 0.0, 0.07), 0.218, 0.034, rot=(-14, 0, 0), squash=1.5), BAND, soft=0.01))
    L.append(Paint(ellipsoid(None, hc + V(0.02, 0.24, 0.04), V(0.05, 0.035, 0.09), rot=(10, 0, 20)), BAND, soft=0.01))
    L.append(Paint(torus(None, J["neck"] + V(0, -0.03, -0.03), 0.15, 0.026, rot=(-22, 0, 0)), JADE, soft=0.008))
    parts = eyes(pr, J, P, iris="#4c8a3e")
    return dict(name="Bao", P=P, J=J, prims=pr, base=WHITE, layers=L, parts=parts, voxel=0.0105, target_tris=16000,
                fur_rough=0.82, style="hero")


# ===================================================================================== MASTER LIN (pangolin mentor)

def master_lin():
    P = dict(hip_z=0.42, hip_w=0.09, thigh=0.19, ankle_h=0.06, foot_len=0.12, pelvis_len=0.09, spine_len=0.13,
             chest_len=0.13, neck_len=0.05, head_r=0.13, shoulder_w=0.18, shoulder_drop=0.04, upper_arm=0.17,
             forearm=0.16, hand=0.08, arm_angle=48, belly_r=0.18, chest_r=V(0.17, 0.15, 0.14), neck_r=0.075,
             arm_r=V(0.065, 0.055, 0.045), hand_r=V(0.045, 0.045, 0.038), leg_r=V(0.09, 0.065, 0.055),
             foot_r=V(0.055, 0.08, 0.04), eye_pos=V(0.055, -0.135, 0.03), eye_r=0.022, brow_pos=V(0.058, -0.12, 0.07),
             ear_pos=V(0.1, 0.0, 0.06), ear_len=0.03, tail_len=0.55, tail_dir=V(0, 1.0, -0.55), tail_root_y=0.12,
             neck_fwd=0.06, head_fwd=0.03, spine_back=0.03)
    J = joints(P)
    pr = body_prims(P, J)
    hc = J["head_c"]
    pr.append(ellipsoid("head", hc, V(0.12, 0.13, 0.115), blend=0.04))
    pr.append(capsule("head", hc + V(0, -0.05, -0.01), hc + V(0, -0.2, -0.05), 0.075, 0.028, blend=0.04))  # long snout
    pr.append(ellipsoid("jaw", hc + V(0, -0.12, -0.065), V(0.045, 0.06, 0.028), blend=0.025))
    pr.append(capsule("tail", J["hips"] + V(0, 0.12, -0.04), J["hips"] + V(0, 0.36, -0.18), 0.11, 0.08, blend=0.06))
    pr.append(capsule("tail2", J["hips"] + V(0, 0.36, -0.18), J["hips"] + V(0, 0.6, -0.36), 0.08, 0.03, blend=0.05))
    for sx, s in ((1, "L"), (-1, "R")):
        pr.append(ellipsoid(f"brow.{s}", hc + V(0.06 * sx, -0.105, 0.065), V(0.035, 0.02, 0.014), rot=(0, -15 * sx, 0), blend=0.012))
        pr.append(ellipsoid(f"ear.{s}", hc + V(0.1 * sx, 0.0, 0.045), V(0.02, 0.015, 0.025), blend=0.012))
    # robe: wide-sleeved scholar robe (bulges at sleeves + skirt)
    pr.append(capsule("hips", J["hips"] + V(0, 0, 0.05), J["hips"] + V(0, 0, -0.18), 0.2, 0.25, blend=0.06))
    for s in ("L", "R"):
        el, wr = J[f"elbow.{s}"], J[f"wrist.{s}"]
        pr.append(capsule(f"forearm.{s}", el, wr + (wr - el) * 0.05, 0.07, 0.1, blend=0.03))
    pr.append(ellipsoid("jaw", hc + V(0, -0.11, -0.12), V(0.03, 0.025, 0.07), blend=0.015))  # wispy white beard
    SCALE, SKIN = srgb("#9a7a4a"), srgb("#d8b39a")
    ROBE, TRIM, SASH = srgb("#4d2a6b"), srgb("#d9b24c"), srgb("#2f6b55")
    L = []
    scales = lambda v: 0.55 + 0.45 * np.clip(np.sin(v[:, 2] * 95.0 + np.sin(v[:, 0] * 60) * 1.5) * 3, 0, 1)
    L.append(Paint(ALL, SCALE * 0.55, where=lambda v: 1 - scales(v)))
    L.append(Paint(ellipsoid(None, hc + V(0, -0.12, -0.03), V(0.12, 0.14, 0.1)), SKIN, soft=0.02))
    L.append(Paint(ALL, ROBE, where=lambda v: zone(lo=0.12, hi=J["neck"][2] - 0.01)(v) * np.clip((v[:, 1] - 0.22) * -40 + 1, 0, 1)))
    L.append(Paint(ALL, TRIM, where=lambda v: zone(lo=0.12, hi=J["neck"][2])(v) * np.clip(1 - np.abs(v[:, 0] - 0.02 + v[:, 2] * 0.0) / 0.015, 0, 1)
                   * np.clip(-v[:, 1] * 20, 0, 1)))
    L.append(Paint(ALL, SASH, where=zone(lo=J["spine"][2] - 0.06, hi=J["spine"][2] - 0.01)))
    for s in ("L", "R"):
        L.append(Paint(capsule(None, J[f"wrist.{s}"] + (J[f"wrist.{s}"] - J[f"elbow.{s}"]) * 0.02, J[f"wrist.{s}"] - (J[f"wrist.{s}"] - J[f"elbow.{s}"]) * 0.15, 0.11),
                       TRIM, soft=0.01))
    L.append(Paint(ellipsoid(None, hc + V(0, -0.11, -0.12), V(0.04, 0.035, 0.08)), srgb("#f2efe8"), soft=0.01))
    L.append(Paint(sphere(None, hc + V(0, -0.205, -0.05), 0.03), srgb("#3a2a28"), soft=0.008))
    for sx in (1, -1):
        L.append(Paint(ellipsoid(None, hc + V(0.06 * sx, -0.105, 0.065), V(0.04, 0.03, 0.02)), srgb("#f2efe8"), soft=0.006))
    parts = eyes(pr, J, P, iris="#6b4a2a", size=1.0)
    # bamboo walking staff (rigid prop in right hand)
    w = J["wrist.R"] + V(-0.02, -0.04, 0.0)
    staff = [("hand.R", capsule(None, w + V(0, 0, -0.42), w + V(0, 0, 0.75), 0.018), srgb("#8fae4a"), "wood")]
    for k in range(-1, 4):
        staff.append(("hand.R", torus(None, w + V(0, 0, k * 0.26), 0.019, 0.006), srgb("#6c8a33"), "wood"))
    return dict(name="MasterLin", P=P, J=J, prims=pr, base=SCALE, layers=L, parts=parts + staff, voxel=0.008,
                target_tris=12000, fur_rough=0.6, style="elder")


# ===================================================================================== WOLF BANDIT

def wolf(variant="bandit"):
    P = dict(hip_z=0.86, hip_w=0.1, thigh=0.4, ankle_h=0.1, foot_len=0.2, pelvis_len=0.12, spine_len=0.2,
             chest_len=0.22, neck_len=0.08, head_r=0.15, shoulder_w=0.24, shoulder_drop=0.05, upper_arm=0.3,
             forearm=0.27, hand=0.12, arm_angle=48, belly_r=0.17, chest_r=V(0.22, 0.17, 0.2), neck_r=0.08,
             arm_r=V(0.068, 0.055, 0.045), hand_r=V(0.05, 0.055, 0.045), leg_r=V(0.095, 0.065, 0.05),
             foot_r=V(0.06, 0.12, 0.045), eye_pos=V(0.06, -0.12, 0.05), eye_r=0.028, brow_pos=V(0.065, -0.115, 0.085),
             ear_pos=V(0.085, 0.02, 0.13), ear_len=0.14, ear_dir=V(0.25, 0.1, 1.0), tail_len=0.5,
             tail_dir=V(0, 1.0, -0.75), tail_root_y=0.14, neck_fwd=0.05, head_fwd=0.02, chest_back=0.02,
             pelvis_s=V(0.75, 0.8, 0.85))
    J = joints(P)
    pr = body_prims(P, J)
    hc = J["head_c"]
    pr.append(ellipsoid("head", hc, V(0.135, 0.14, 0.13), blend=0.04))
    pr.append(capsule("head", hc + V(0, -0.06, -0.02), hc + V(0, -0.25, -0.045), 0.075, 0.04, blend=0.035))  # snout
    pr.append(ellipsoid("jaw", hc + V(0, -0.17, -0.085), V(0.05, 0.09, 0.025), blend=0.02))
    pr.append(sphere("head", hc + V(0, -0.29, -0.04), 0.026, blend=0.01))  # nose
    for sx, s in ((1, "L"), (-1, "R")):
        a = hc + V(0.085 * sx, 0.02, 0.1)
        pr.append(capsule(f"ear.{s}", a, a + V(0.03 * sx, 0.01, 0.13), 0.045, 0.006, blend=0.02))
        pr.append(ellipsoid("head", hc + V(0.11 * sx, -0.02, -0.06), V(0.05, 0.06, 0.06), blend=0.04))  # cheek ruff
        pr.append(ellipsoid(f"brow.{s}", hc + V(0.06 * sx, -0.115, 0.085), V(0.04, 0.02, 0.014), rot=(0, -20 * sx, 0), blend=0.012))
    pr.append(capsule("tail", J["hips"] + V(0, 0.14, -0.04), J["hips"] + V(0, 0.32, -0.2), 0.05, 0.075, blend=0.03))
    pr.append(capsule("tail2", J["hips"] + V(0, 0.32, -0.2), J["hips"] + V(0, 0.47, -0.42), 0.075, 0.02, blend=0.04))
    pr.append(ellipsoid("chest", J["chest"] + V(0, -0.1, 0.06), V(0.15, 0.08, 0.14), blend=0.05))  # chest ruff
    # leather vest shoulder guard (rigid-ish)
    pr.append(ellipsoid("shoulder.L", J["shoulder.L"] + V(0.0, 0, 0.04), V(0.09, 0.1, 0.05), rot=(0, -25, 0), blend=0.012))
    FUR = srgb("#6e6f78") if variant == "bandit" else srgb("#8a6a4c")
    LIGHT = srgb("#c9c6c0") if variant == "bandit" else srgb("#d8c3a0")
    DARK = srgb("#3a3b42") if variant == "bandit" else srgb("#4a3424")
    VEST, PANTS = srgb("#4a3020"), srgb("#262229")
    BAND = srgb("#a3241e") if variant == "bandit" else srgb("#3f7a2e")
    L = [Paint(ALL, DARK, where=lambda v: np.clip((v[:, 1] - 0.03) / 0.06, 0, 1) * zone(lo=0.9)(v)),
         Paint(ellipsoid(None, J["chest"] + V(0, -0.12, 0.0), V(0.14, 0.1, 0.24)), LIGHT, soft=0.04),
         Paint(capsule(None, hc + V(0, -0.1, -0.06), hc + V(0, -0.26, -0.07), 0.05), LIGHT, soft=0.02),
         Paint(sphere(None, hc + V(0, -0.29, -0.04), 0.03), srgb("#141316"), soft=0.006),
         Paint(capsule(None, J["hips"] + V(0, 0.42, -0.34), J["hips"] + V(0, 0.5, -0.45), 0.06), LIGHT, soft=0.03),
         Paint(ALL, PANTS, where=zone(lo=J["knee.L"][2] - 0.14, hi=J["spine"][2] - 0.02)),
         Paint(ALL, VEST, where=lambda v: zone(lo=J["spine"][2] - 0.04, hi=J["neck"][2] + 0.01)(v) * np.clip((0.27 - np.abs(v[:, 0])) / 0.02, 0, 1)
               * np.clip(1 - np.clip((0.05 - np.abs(v[:, 0])) / 0.02, 0, 1) * np.clip((-v[:, 1] - 0.05) / 0.02, 0, 1), 0, 1)),
         Paint(ellipsoid(None, J["shoulder.L"] + V(0.0, 0, 0.04), V(0.1, 0.11, 0.065), rot=(0, -25, 0)), srgb("#5d4630"), soft=0.006),
         Paint(ALL, srgb("#2a1c14"), where=zone(lo=J["spine"][2] - 0.06, hi=J["spine"][2] - 0.02)),
         Paint(torus(None, hc + V(0, -0.02, 0.06), 0.13, 0.03, rot=(-20, 0, 0), squash=1.6), BAND, soft=0.006)]
    pr.append(torus("head", hc + V(0, -0.02, 0.06), 0.13, 0.017, rot=(-20, 0, 0), squash=1.5, blend=0.01))
    parts = eyes(pr, J, P, iris="#d9a21b", size=1.0)
    w = J["wrist.R"]
    hd = (J["hand_tip.R"] - w)
    hd /= np.linalg.norm(hd)
    grip = w + hd * 0.06
    blade_dir = V(0, -0.35, 1.0)
    blade_dir /= np.linalg.norm(blade_dir)
    if variant == "bandit":  # broad dao sabre
        sword = [("hand.R", capsule(None, grip - blade_dir * 0.08, grip + blade_dir * 0.06, 0.016), srgb("#3a2414"), "wood"),
                 ("hand.R", ellipsoid(None, grip + blade_dir * 0.075, V(0.05, 0.05, 0.012), rot=(-20, 0, 0)), srgb("#b08a3a"), "metal"),
                 ("hand.R", capsule(None, grip + blade_dir * 0.09, grip + blade_dir * 0.62, 0.032, 0.045), srgb("#c9ccd2"), "metal")]
    else:  # scout: short twin knives
        sword = [("hand.R", capsule(None, grip - blade_dir * 0.05, grip + blade_dir * 0.04, 0.013), srgb("#2c1c12"), "wood"),
                 ("hand.R", capsule(None, grip + blade_dir * 0.05, grip + blade_dir * 0.3, 0.022, 0.006), srgb("#c9ccd2"), "metal")]
    return dict(name="Wolf" + ("" if variant == "bandit" else "Scout"), P=P, J=J, prims=pr, base=FUR, layers=L,
                parts=parts + sword, voxel=0.0095, target_tris=11000, fur_rough=0.85, style="wolf")


# ===================================================================================== BOAR BRUTE / IRON TUSK

def boar(boss=False):
    k = 1.38 if boss else 1.0
    P = dict(hip_z=0.7 * k, hip_w=0.16 * k, thigh=0.3 * k, ankle_h=0.09 * k, foot_len=0.17 * k, pelvis_len=0.14 * k,
             spine_len=0.2 * k, chest_len=0.22 * k, neck_len=0.04 * k, head_r=0.2 * k, shoulder_w=0.38 * k,
             shoulder_drop=0.08 * k, upper_arm=0.3 * k, forearm=0.28 * k, hand=0.13 * k, arm_angle=50,
             belly_r=0.33 * k, chest_r=V(0.36, 0.27, 0.26) * k, neck_r=0.17 * k, arm_r=V(0.12, 0.1, 0.085) * k,
             hand_r=V(0.08, 0.08, 0.07) * k, leg_r=V(0.15, 0.11, 0.09) * k, foot_r=V(0.085, 0.12, 0.06) * k,
             eye_pos=V(0.08, -0.17, 0.06) * k, eye_r=0.026 * k, brow_pos=V(0.085, -0.17, 0.1) * k,
             ear_pos=V(0.14, 0.02, 0.14) * k, ear_len=0.1 * k, ear_dir=V(1.0, 0.2, 0.6), tail_len=0.12 * k,
             neck_fwd=0.1 * k, head_fwd=0.06 * k, chest_back=0.04 * k, bulk=k)
    J = joints(P)
    pr = body_prims(P, J)
    hc = J["head_c"]
    pr.append(ellipsoid("head", hc, V(0.2, 0.2, 0.19) * k, blend=0.06 * k))
    pr.append(capsule("head", hc + V(0, -0.08, -0.04) * k, hc + V(0, -0.27, -0.06) * k, 0.11 * k, 0.085 * k, blend=0.04 * k))
    pr.append(ellipsoid("head", hc + V(0, -0.3, -0.06) * k, V(0.085, 0.03, 0.07) * k, blend=0.015 * k))  # snout disc
    pr.append(ellipsoid("jaw", hc + V(0, -0.17, -0.15) * k, V(0.11, 0.11, 0.05) * k, blend=0.03 * k))
    pr.append(ellipsoid("chest", J["chest"] + V(0, 0.08, 0.12) * k, V(0.3, 0.2, 0.16) * k, blend=0.08 * k))  # hump
    for sx, s in ((1, "L"), (-1, "R")):
        a = hc + V(0.13 * sx, 0.02, 0.12) * k
        pr.append(ellipsoid(f"ear.{s}", a + V(0.04 * sx, 0, 0.02) * k, V(0.07, 0.02, 0.045) * k, rot=(0, -35 * sx, 0), blend=0.02 * k))
        pr.append(ellipsoid(f"brow.{s}", hc + V(0.08 * sx, -0.17, 0.1) * k, V(0.05, 0.022, 0.018) * k, rot=(0, -18 * sx, 0), blend=0.015 * k))
    tusks = []
    TUSK = srgb("#e8c85a") if boss else srgb("#efe6cf")
    for sx in (1, -1):
        b = hc + V(0.07 * sx, -0.25, -0.12) * k
        tusks.append(("jaw", capsule(None, b, b + V(0.04 * sx, -0.03, 0.13) * k, 0.022 * k, 0.004 * k), TUSK, "tusk"))
    FUR = srgb("#3b2a22") if boss else srgb("#5a3d2b")
    DARK = srgb("#1d1512") if boss else srgb("#2f1f16")
    SNOUT = srgb("#b87a6e")
    L = [Paint(ALL, DARK, where=lambda v: np.clip((v[:, 1] - 0.0) / 0.1, 0, 1) * zone(lo=J["spine"][2])(v)),
         Paint(capsule(None, hc + V(0, -0.2, -0.05) * k, hc + V(0, -0.33, -0.06) * k, 0.09 * k), SNOUT, soft=0.03 * k),
         Paint(sphere(None, hc + V(0.03, -0.31, -0.055) * k, 0.012 * k), srgb("#1a0f0d"), soft=0.004),
         Paint(sphere(None, hc + V(-0.03, -0.31, -0.055) * k, 0.012 * k), srgb("#1a0f0d"), soft=0.004),
         Paint(ALL, srgb("#3b3530") if not boss else srgb("#2b2020"), where=zone(lo=J["knee.L"][2] - 0.12 * k, hi=J["spine"][2] - 0.04 * k)),
         Paint(ALL, srgb("#4a2e1a"), where=zone(lo=J["spine"][2] - 0.1 * k, hi=J["spine"][2] - 0.02 * k))]
    armor = []
    METAL = srgb("#7d8188") if not boss else srgb("#55585f")
    for sx, s in ((1, "L"), (-1, "R")):
        sh = J[f"shoulder.{s}"]
        armor.append((f"upper_arm.{s}", ellipsoid(None, sh + V(0.02 * sx, 0, 0.06) * k, V(0.15, 0.17, 0.08) * k, rot=(0, -30 * sx, 0)), METAL, "metal"))
        armor.append((f"upper_arm.{s}", ellipsoid(None, sh + V(0.06 * sx, 0, 0.0) * k, V(0.12, 0.15, 0.06) * k, rot=(0, -55 * sx, 0)), METAL * 0.8, "metal"))
    armor.append(("hips", torus(None, J["spine"] + V(0, -0.02, -0.07) * k, 0.33 * k, 0.04 * k, rot=(6, 0, 0), squash=1.6), srgb("#5c3a22"), "leather"))
    armor.append(("hips", sphere(None, J["spine"] + V(0, -0.36, -0.08) * k, 0.07 * k), srgb("#c9a43c"), "metal"))
    w = J["wrist.R"]
    hd = (J["hand_tip.R"] - w)
    hd /= np.linalg.norm(hd)
    grip = w + hd * 0.07 * k
    up = V(0, -0.2, 1.0)
    up /= np.linalg.norm(up)
    if boss:
        armor.append(("chest", ellipsoid(None, J["chest"] + V(0, -0.16, 0.08) * k, V(0.3, 0.12, 0.2) * k), METAL, "metal"))
        armor.append(("head", ellipsoid(None, hc + V(0, 0.02, 0.1) * k, V(0.19, 0.2, 0.12) * k), METAL, "metal"))  # helmet
        for sx in (1, -1):
            armor.append(("head", capsule(None, hc + V(0.12 * sx, 0.02, 0.16) * k, hc + V(0.26 * sx, 0.0, 0.34) * k, 0.035 * k, 0.005), srgb("#e3d6b0"), "tusk"))
        weapon = [("hand.R", capsule(None, grip - up * 0.25 * k, grip + up * 0.75 * k, 0.028 * k), srgb("#3a2618"), "wood"),
                  ("hand.R", box(None, grip + up * 0.82 * k, V(0.18, 0.13, 0.13) * k, round=0.03 * k), srgb("#4d5057"), "metal"),
                  ("hand.R", torus(None, grip + up * 0.66 * k, 0.04 * k, 0.012 * k), srgb("#c9a43c"), "metal")]
        L.append(Paint(capsule(None, hc + V(0.06, -0.1, 0.12) * k, hc + V(0.1, -0.16, -0.02) * k, 0.008 * k), srgb("#8a5a4e"), soft=0.004))  # scar
    else:
        weapon = [("hand.R", capsule(None, grip - up * 0.12, grip + up * 0.3, 0.03, 0.05), srgb("#5a3a20"), "wood"),
                  ("hand.R", capsule(None, grip + up * 0.3, grip + up * 0.62, 0.075, 0.095), srgb("#6e4a2a"), "wood"),
                  ("hand.R", torus(None, grip + up * 0.45, 0.085, 0.015), srgb("#55585f"), "metal")]
    parts = eyes(pr, J, P, iris="#b8321c" if boss else "#6a3a1a", size=1.0)
    return dict(name="IronTusk" if boss else "Boar", P=P, J=J, prims=pr, base=FUR, layers=L,
                parts=parts + tusks + armor + weapon, voxel=0.012 * k, target_tris=16000 if boss else 12000,
                fur_rough=0.9, style="boar")


# ===================================================================================== VILLAGERS

def villager(kind="rabbit", palette=0):
    if kind == "rabbit":
        P = dict(hip_z=0.42, hip_w=0.08, thigh=0.19, ankle_h=0.05, foot_len=0.17, pelvis_len=0.09, spine_len=0.12,
                 chest_len=0.13, neck_len=0.04, head_r=0.14, shoulder_w=0.16, shoulder_drop=0.04, upper_arm=0.15,
                 forearm=0.14, hand=0.07, arm_angle=50, belly_r=0.15, chest_r=V(0.15, 0.13, 0.13), neck_r=0.07,
                 arm_r=V(0.05, 0.042, 0.035), hand_r=V(0.04, 0.04, 0.034), leg_r=V(0.08, 0.055, 0.045),
                 foot_r=V(0.05, 0.11, 0.035), eye_pos=V(0.065, -0.115, 0.03), eye_r=0.03, brow_pos=V(0.065, -0.11, 0.08),
                 ear_pos=V(0.05, 0.02, 0.12), ear_len=0.26, ear_dir=V(0.15, 0.15, 1.0), tail_len=0.05)
        FUR = [srgb("#d9c7a8"), srgb("#a88a6a")][palette % 2]
        CLOTH = [srgb("#3f7a8c"), srgb("#a8463a")][palette % 2]
    elif kind == "pig":
        P = dict(hip_z=0.5, hip_w=0.11, thigh=0.22, ankle_h=0.06, foot_len=0.12, pelvis_len=0.1, spine_len=0.14,
                 chest_len=0.15, neck_len=0.03, head_r=0.16, shoulder_w=0.22, shoulder_drop=0.05, upper_arm=0.18,
                 forearm=0.16, hand=0.08, arm_angle=48, belly_r=0.24, chest_r=V(0.21, 0.17, 0.16), neck_r=0.11,
                 arm_r=V(0.07, 0.06, 0.05), hand_r=V(0.05, 0.05, 0.042), leg_r=V(0.1, 0.075, 0.06),
                 foot_r=V(0.055, 0.08, 0.04), eye_pos=V(0.07, -0.13, 0.05), eye_r=0.024, brow_pos=V(0.07, -0.13, 0.09),
                 ear_pos=V(0.11, 0.0, 0.12), ear_len=0.08, ear_dir=V(1.0, -0.3, 0.6), tail_len=0.08)
        FUR = [srgb("#e7a7a0"), srgb("#d2938a")][palette % 2]
        CLOTH = [srgb("#6b5a2c"), srgb("#2c4a6b")][palette % 2]
    else:  # sheep
        P = dict(hip_z=0.48, hip_w=0.1, thigh=0.21, ankle_h=0.06, foot_len=0.1, pelvis_len=0.1, spine_len=0.13,
                 chest_len=0.14, neck_len=0.04, head_r=0.13, shoulder_w=0.2, shoulder_drop=0.05, upper_arm=0.17,
                 forearm=0.15, hand=0.07, arm_angle=48, belly_r=0.22, chest_r=V(0.2, 0.17, 0.16), neck_r=0.09,
                 arm_r=V(0.055, 0.045, 0.038), hand_r=V(0.04, 0.042, 0.036), leg_r=V(0.07, 0.05, 0.04),
                 foot_r=V(0.045, 0.07, 0.035), eye_pos=V(0.06, -0.12, 0.04), eye_r=0.024, brow_pos=V(0.06, -0.11, 0.08),
                 ear_pos=V(0.1, 0.0, 0.05), ear_len=0.08, ear_dir=V(1.0, 0.0, -0.3), tail_len=0.05)
        FUR = srgb("#f1ede2")
        CLOTH = [srgb("#7a3f6b"), srgb("#3f6b46")][palette % 2]
    J = joints(P)
    pr = body_prims(P, J)
    hc = J["head_c"]
    L = []
    if kind == "rabbit":
        pr.append(ellipsoid("head", hc, V(0.13, 0.125, 0.13), blend=0.04))
        pr.append(ellipsoid("head", hc + V(0, -0.1, -0.04), V(0.075, 0.06, 0.055), blend=0.03))
        pr.append(ellipsoid("jaw", hc + V(0, -0.1, -0.08), V(0.045, 0.045, 0.03), blend=0.02))
        for sx, s in ((1, "L"), (-1, "R")):
            a = hc + V(0.05 * sx, 0.02, 0.1)
            pr.append(capsule(f"ear.{s}", a, a + V(0.04 * sx, 0.04, 0.25), 0.035, 0.03, blend=0.02))
            pr.append(ellipsoid(f"brow.{s}", hc + V(0.065 * sx, -0.105, 0.08), V(0.03, 0.015, 0.01), blend=0.01))
            L.append(Paint(capsule(None, a + V(0.0, -0.025, 0.03), a + V(0.04 * sx, 0.0, 0.24), 0.02), srgb("#e3a49e"), soft=0.01))
        L.append(Paint(sphere(None, hc + V(0, -0.155, -0.025), 0.018), srgb("#c76a72"), soft=0.006))
    elif kind == "pig":
        pr.append(ellipsoid("head", hc, V(0.16, 0.15, 0.15), blend=0.05))
        pr.append(capsule("head", hc + V(0, -0.1, -0.03), hc + V(0, -0.19, -0.035), 0.065, 0.06, blend=0.02))
        pr.append(ellipsoid("jaw", hc + V(0, -0.1, -0.1), V(0.07, 0.07, 0.035), blend=0.02))
        for sx, s in ((1, "L"), (-1, "R")):
            pr.append(ellipsoid(f"ear.{s}", hc + V(0.11 * sx, 0.0, 0.13), V(0.06, 0.018, 0.05), rot=(-30, -30 * sx, 0), blend=0.02))
            pr.append(ellipsoid(f"brow.{s}", hc + V(0.07 * sx, -0.13, 0.09), V(0.03, 0.015, 0.01), blend=0.01))
            L.append(Paint(sphere(None, hc + V(0.02 * sx, -0.25, -0.035), 0.012), srgb("#7a3a3a"), soft=0.004))
        # straw hat
        pr.append(ellipsoid("head", hc + V(0, 0.0, 0.17), V(0.32, 0.32, 0.03), blend=0.01))
        pr.append(ellipsoid("head", hc + V(0, 0.0, 0.21), V(0.12, 0.12, 0.08), blend=0.02))
        L.append(Paint(ellipsoid(None, hc + V(0, 0.0, 0.19), V(0.34, 0.34, 0.12)), srgb("#d9b86a"), soft=0.01))
    else:
        pr.append(ellipsoid("head", hc + V(0, -0.03, -0.01), V(0.1, 0.14, 0.11), rot=(20, 0, 0), blend=0.04))
        pr.append(ellipsoid("jaw", hc + V(0, -0.11, -0.08), V(0.05, 0.05, 0.03), blend=0.02))
        for sx, s in ((1, "L"), (-1, "R")):
            pr.append(ellipsoid(f"ear.{s}", hc + V(0.11 * sx, 0.0, 0.03), V(0.06, 0.02, 0.025), rot=(0, 20 * sx, 0), blend=0.02))
            pr.append(ellipsoid(f"brow.{s}", hc + V(0.06 * sx, -0.11, 0.08), V(0.03, 0.015, 0.01), blend=0.01))
        rng = np.random.default_rng(7)
        wool = []
        for _ in range(70):  # wool puffs over body & head top
            t = rng.uniform(0, 1)
            z = J["hips"][2] - 0.05 + t * (J["neck"][2] - J["hips"][2] + 0.1)
            ang = rng.uniform(0, 2 * np.pi)
            rr = 0.2 if z < J["chest"][2] else 0.17
            wool.append(sphere("spine" if z < J["chest"][2] else "chest", V(np.cos(ang) * rr, np.sin(ang) * rr * 0.85, z), rng.uniform(0.06, 0.085), blend=0.03))
        for _ in range(12):
            ang = rng.uniform(0, 2 * np.pi)
            wool.append(sphere("head", hc + V(np.cos(ang) * 0.07, np.sin(ang) * 0.07 + 0.03, 0.1), 0.045, blend=0.02))
        pr += wool
        L.append(Paint(ellipsoid(None, hc + V(0, -0.05, -0.03), V(0.11, 0.15, 0.115), rot=(20, 0, 0)), srgb("#2a2524"), soft=0.015))
        L.append(Paint(ellipsoid(None, hc + V(0, 0.0, 0.03), V(0.14, 0.1, 0.12)), srgb("#2a2524"), where=lambda v: 1 - zone(lo=hc[2] + 0.07)(v), soft=0.02))
        L.append(Paint(ALL, srgb("#2a2524"), where=zone(hi=J["knee.L"][2] - 0.05)))
        L.append(Paint(ALL, srgb("#2a2524"), where=lambda v: np.clip((np.abs(v[:, 0]) - 0.24) / 0.02, 0, 1)))
    # simple tunic + trousers
    L.append(Paint(ALL, CLOTH, where=lambda v: zone(lo=J["hips"][2] - 0.08, hi=J["neck"][2] - 0.01)(v)
                   * np.clip((P["shoulder_w"] + 0.06 - np.abs(v[:, 0])) / 0.02, 0, 1)))
    L.append(Paint(ALL, CLOTH * 0.6, where=zone(lo=J["knee.L"][2] - 0.04, hi=J["hips"][2] - 0.07)))
    L.append(Paint(ALL, srgb("#d8c48a"), where=zone(lo=J["spine"][2] - 0.07, hi=J["spine"][2] - 0.03)))
    parts = eyes(pr, J, P, iris={"rabbit": "#5a3a22", "pig": "#3a2a20", "sheep": "#6a5a2a"}[kind], pupil="#0b0b0e")
    return dict(name=f"Villager_{kind}{palette}", P=P, J=J, prims=pr, base=FUR, layers=L, parts=parts, voxel=0.0085,
                target_tris=7000, fur_rough=0.85, style="villager")


ALL_CHARACTERS = {
    "bao": bao,
    "master_lin": master_lin,
    "wolf": lambda: wolf("bandit"),
    "wolf_scout": lambda: wolf("scout"),
    "boar": lambda: boar(False),
    "iron_tusk": lambda: boar(True),
    "villager_rabbit": lambda: villager("rabbit", 0),
    "villager_pig": lambda: villager("pig", 1),
    "villager_sheep": lambda: villager("sheep", 0),
}
