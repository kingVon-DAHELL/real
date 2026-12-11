"""Shared biped skeleton + body construction for every character in Bamboo Fist.

All characters share one bone hierarchy (names below) so the animation library in anim.py can drive
any of them; proportions differ per character. Blender convention: Z up, character faces -Y,
character's left side is +X (".L" bones).
"""
from __future__ import annotations

import numpy as np

from sdf import capsule, ellipsoid, sphere, torus, box

V = lambda *a: np.array(a, dtype=float)  # noqa: E731


def joints(P):
    """Joint positions from a proportions dict P."""
    J = {}
    hz, hw = P["hip_z"], P["hip_w"]
    J["root"] = V(0, 0, 0)
    J["hips"] = V(0, P.get("hip_y", 0.0), hz + 0.02)
    J["spine"] = J["hips"] + V(0, 0, P["pelvis_len"])
    J["chest"] = J["spine"] + V(0, P.get("spine_back", 0.0), P["spine_len"])
    J["neck"] = J["chest"] + V(0, P.get("chest_back", 0.0), P["chest_len"])
    J["head"] = J["neck"] + V(0, -P.get("neck_fwd", 0.02), P["neck_len"])
    J["head_c"] = J["head"] + V(0, -P.get("head_fwd", 0.0), P["head_r"] * 0.92)
    J["head_top"] = J["head_c"] + V(0, 0, P["head_r"] * 1.05)
    a = np.radians(P.get("arm_angle", 40.0))
    d = V(np.cos(a), 0.0, -np.sin(a))
    J["clav.L"] = V(P.get("clav_in", 0.05), J["neck"][1], J["neck"][2] - 0.03)
    J["shoulder.L"] = V(P["shoulder_w"], J["neck"][1] + 0.01, J["neck"][2] - P.get("shoulder_drop", 0.05))
    J["elbow.L"] = J["shoulder.L"] + d * P["upper_arm"] + V(0, 0.025, 0)
    J["wrist.L"] = J["elbow.L"] + d * P["forearm"] + V(0, -0.02, 0)
    J["hand_tip.L"] = J["wrist.L"] + d * P["hand"]
    J["hip.L"] = V(hw, J["hips"][1], hz)
    J["knee.L"] = V(hw * 1.03, J["hips"][1] - 0.02, hz - P["thigh"])
    J["ankle.L"] = V(hw * 1.02, J["hips"][1] + 0.0, P["ankle_h"])
    J["toe.L"] = V(hw * 1.02, J["hips"][1] - P["foot_len"], 0.025)
    for k in list(J):
        if k.endswith(".L"):
            p = J[k].copy()
            p[0] = -p[0]
            J[k[:-2] + ".R"] = p
    return J


def bones(P, J, extra=None):
    """Bone table: name -> (head, tail, parent, roll_axis). roll_axis aligns the bone's local Z."""
    fwd, up = V(0, -1, 0), V(0, 0, 1)
    B = {}
    B["root"] = (J["root"], J["root"] + V(0, 0, 0.12), None, fwd)
    B["hips"] = (J["hips"], J["spine"], "root", fwd)
    B["spine"] = (J["spine"], J["chest"], "hips", fwd)
    B["belly"] = (J["spine"] + V(0, -P["belly_r"] * 0.55, 0.02), J["spine"] + V(0, -P["belly_r"] * 1.1, 0.02), "spine", up)
    B["chest"] = (J["chest"], J["neck"], "spine", fwd)
    B["neck"] = (J["neck"], J["head"], "chest", fwd)
    B["head"] = (J["head"], J["head_top"], "neck", fwd)
    hc = J["head_c"]
    hr = P["head_r"]
    jaw_p = hc + V(0, -hr * 0.25, -hr * 0.35)
    B["jaw"] = (jaw_p, jaw_p + V(0, -hr * 0.7, -hr * 0.25), "head", up)
    for s, sx in (("L", 1), ("R", -1)):
        e = P["eye_pos"] * V(sx, 1, 1) + hc
        B[f"eye.{s}"] = (e, e + V(0, -0.05, 0), "head", up)
        br = P["brow_pos"] * V(sx, 1, 1) + hc
        B[f"brow.{s}"] = (br, br + V(0, -0.04, 0), "head", up)
        ea = P["ear_pos"] * V(sx, 1, 1) + hc
        et = ea + P.get("ear_dir", V(0.3, 0, 1.0)) * V(sx, 1, 1) * P.get("ear_len", 0.08)
        B[f"ear.{s}"] = (ea, et, "head", fwd)
        B[f"shoulder.{s}"] = (J[f"clav.{s}"], J[f"shoulder.{s}"], "chest", fwd)
        B[f"upper_arm.{s}"] = (J[f"shoulder.{s}"], J[f"elbow.{s}"], f"shoulder.{s}", fwd)
        B[f"forearm.{s}"] = (J[f"elbow.{s}"], J[f"wrist.{s}"], f"upper_arm.{s}", fwd)
        B[f"hand.{s}"] = (J[f"wrist.{s}"], J[f"hand_tip.{s}"], f"forearm.{s}", fwd)
        B[f"thigh.{s}"] = (J[f"hip.{s}"], J[f"knee.{s}"], "hips", fwd)
        B[f"shin.{s}"] = (J[f"knee.{s}"], J[f"ankle.{s}"], f"thigh.{s}", fwd)
        B[f"foot.{s}"] = (J[f"ankle.{s}"], J[f"toe.{s}"], f"shin.{s}", up)
    tl = P.get("tail_len", 0.06)
    t0 = J["hips"] + V(0, P.get("tail_root_y", 0.18), -0.04)
    tdir = P.get("tail_dir", V(0, 1, -0.3))
    tdir = tdir / np.linalg.norm(tdir)
    B["tail"] = (t0, t0 + tdir * tl * 0.5, "hips", up)
    B["tail2"] = (t0 + tdir * tl * 0.5, t0 + tdir * tl, "tail", up)
    if extra:
        B.update(extra(J))
    return B


BONE_ORDER = ["root", "hips", "spine", "belly", "chest", "neck", "head", "jaw",
              "eye.L", "eye.R", "brow.L", "brow.R", "ear.L", "ear.R",
              "shoulder.L", "upper_arm.L", "forearm.L", "hand.L",
              "shoulder.R", "upper_arm.R", "forearm.R", "hand.R",
              "thigh.L", "shin.L", "foot.L", "thigh.R", "shin.R", "foot.R", "tail", "tail2"]


def body_prims(P, J):
    """Generic chubby-cartoon biped body. Species modules add heads/features on top."""
    pr = []
    s = P.get("bulk", 1.0)
    hz = P["hip_z"]
    # torso masses -------------------------------------------------------------------------
    pr.append(ellipsoid("hips", J["hips"] + V(0, 0.01, 0.04), V(0.25, 0.2, 0.19) * P.get("pelvis_s", V(1, 1, 1)) * s, blend=0.09))
    br = P["belly_r"]
    bc = J["spine"] + V(0, -br * 0.22, 0.03)
    pr.append(ellipsoid("spine", bc + V(0, br * 0.18, 0.0), V(br * 0.92, br * 0.75, br * 0.9), blend=0.09))
    pr.append(ellipsoid("belly", bc + V(0, -br * 0.12, -0.01), V(br * 0.95, br * 0.82, br * 0.92) * P.get("belly_s", V(1, 1, 1)), blend=0.08))
    cr = P["chest_r"]
    pr.append(ellipsoid("chest", J["chest"] + V(0, 0.0, P["chest_len"] * 0.45), V(cr[0], cr[1], cr[2]), blend=0.09))
    # neck
    pr.append(capsule("neck", J["neck"] + V(0, 0, -0.02), J["head"] + V(0, 0, 0.03), P["neck_r"], P["neck_r"] * 0.95, blend=0.07))
    # arms -----------------------------------------------------------------------------------
    for sd in ("L", "R"):
        sh, el, wr, ht = J[f"shoulder.{sd}"], J[f"elbow.{sd}"], J[f"wrist.{sd}"], J[f"hand_tip.{sd}"]
        pr.append(capsule(f"shoulder.{sd}", J[f"clav.{sd}"] + V(0, 0, -0.01), sh, P["arm_r"][0] * 0.85, P["arm_r"][0], blend=0.07))
        pr.append(sphere(f"upper_arm.{sd}", sh + (el - sh) * 0.12, P["arm_r"][0] * 1.08, blend=0.05))
        pr.append(capsule(f"upper_arm.{sd}", sh, el, P["arm_r"][0], P["arm_r"][1], blend=0.045))
        pr.append(capsule(f"forearm.{sd}", el, wr, P["arm_r"][1] * 1.02, P["arm_r"][2], blend=0.04))
        hd = (ht - wr) / np.linalg.norm(ht - wr)
        hr = P["hand_r"]
        # mitten paw oriented along the hand
        side = V(1 if sd == "L" else -1, 0, 0)
        pr.append(ellipsoid(f"hand.{sd}", wr + hd * hr[1] * 0.85, V(hr[0], hr[1], hr[2]),
                            rot=(0, np.degrees(np.arctan2(hd[2], abs(hd[0]))) * (1 if sd == "L" else -1), 0), blend=0.03))
        # thumb nub
        pr.append(sphere(f"hand.{sd}", wr + hd * hr[1] * 0.6 + V(0, -hr[1] * 0.75, 0.0), hr[0] * 0.42, blend=0.02))
    # legs -------------------------------------------------------------------------------------
    for sd in ("L", "R"):
        hp, kn, an, to = J[f"hip.{sd}"], J[f"knee.{sd}"], J[f"ankle.{sd}"], J[f"toe.{sd}"]
        lr = P["leg_r"]
        pr.append(capsule(f"thigh.{sd}", hp + V(0, 0, 0.03), kn, lr[0], lr[1], blend=0.07))
        pr.append(capsule(f"shin.{sd}", kn, an, lr[1] * 0.98, lr[2], blend=0.045))
        fr = P["foot_r"]
        fc = (an + to) * 0.5 + V(0, 0.01, -an[2] * 0.45 + fr[2] * 0.6)
        pr.append(ellipsoid(f"foot.{sd}", fc, V(fr[0], fr[1], fr[2]), blend=0.04))
    return pr


def ray_surface(prims, origin, direction, max_d=1.0):
    """March from origin along direction; return first point where the field crosses zero."""
    from sdf import _dist_only
    d = direction / np.linalg.norm(direction)
    t = 0.0
    p = origin.copy()
    inside = _dist_only(prims, p[None])[0] < 0
    step = 0.002
    while t < max_d:
        t += step
        p = origin + d * t
        now_inside = _dist_only(prims, p[None])[0] < 0
        if now_inside != inside:
            return p
    return origin + d * max_d
