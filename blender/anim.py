"""Procedural keyframe animation library (blender-animation skill workflow).

Clips are authored as *poses* (blocking) on golden frames with per-segment easing (breakdowns/spline),
then sampled every frame. Follow-through and overlap on ears / belly / tail come from a damped-spring
pass driven by the body's own motion (polish). Every clip becomes one Blender action, keyed in
quaternions on the deform skeleton; looping clips are verified with the skill's loop_check.

Rotation convention (character space, degrees, Blender axes, character faces -Y, left = +X):
  pitch (about X): + bends spine/head forward, + swings a hanging limb BACKWARD, + bends knee/elbow back
  yaw   (about Z): + turns toward the character's left
  roll  (about Y): + tilts top toward the character's left / lowers the left arm
Poses are written for the LEFT side; sym() mirrors to the right (yaw and roll negate).
"""
from __future__ import annotations

import json
import math
import os
import sys

import numpy as np

FPS = 30
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)


# ----------------------------------------------------------------------------------- pose helpers
def mirror_name(b):
    return b[:-2] + ".R" if b.endswith(".L") else b[:-2] + ".L" if b.endswith(".R") else b


def sym(d):
    """Copy every .L entry to .R mirrored, unless .R is given explicitly."""
    out = dict(d)
    for k, v in d.items():
        if k.endswith(".L") and mirror_name(k) not in d and isinstance(v, tuple) and len(v) == 3:
            out[mirror_name(k)] = (v[0], -v[1], -v[2])
    return out


def swap(d):
    """Mirror a whole pose left<->right (used for alternate steps / left vs right punches)."""
    out = {}
    for k, v in d.items():
        nk = mirror_name(k) if (k.endswith(".L") or k.endswith(".R")) else k
        if isinstance(v, tuple) and len(v) == 3 and not k.endswith("_loc"):
            if k in ("hips", "spine", "chest", "neck", "head", "jaw", "tail", "tail2", "belly"):
                out[nk] = (v[0], -v[1], -v[2])
            else:
                out[nk] = (v[0], -v[1], -v[2])
        elif k == "hips_loc":
            out[k] = (-v[0], v[1], v[2])
        else:
            out[nk] = v
    return out


def merge(*ds):
    out = {}
    for d in ds:
        out.update(d)
    return out


# ----------------------------------------------------------------------------------- easing
def ease(kind, t):
    t = min(max(t, 0.0), 1.0)
    if kind == "linear":
        return t
    if kind == "in":
        return t * t * t
    if kind == "out":
        return 1 - (1 - t) ** 3
    if kind == "snap":  # fast attack: expo out
        return 1.0 if t >= 1 else 1 - 2 ** (-10 * t)
    if kind == "back":  # overshoot then settle
        c1 = 1.70158 * 1.2
        c3 = c1 + 1
        return 1 + c3 * (t - 1) ** 3 + c1 * (t - 1) ** 2
    if kind == "hold":
        return 0.0 if t < 1 else 1.0
    return t * t * t * (t * (6 * t - 15) + 10)  # smooth (smootherstep)


class Clip:
    def __init__(self, name, length, keys, loop=False, base=None, events=None, spline=None, secondary=1.0):
        self.name = name
        self.length = length  # frames; for loops the last frame == first frame
        self.keys = keys      # [(frame, pose, ease)]
        self.loop = loop
        self.base = base or {}
        self.events = events or []
        self.spline = loop if spline is None else spline
        self.secondary = secondary


def channels(clip):
    names = set(clip.base)
    for _, p, _ in clip.keys:
        names |= set(p)
    return names


def sample(clip):
    """-> dict channel -> array (length+1, 3) of values per frame."""
    out = {}
    n = clip.length + 1
    for ch in channels(clip):
        default = clip.base.get(ch, (1.0,) if ch == "eyes" else (0.0, 0.0, 0.0))
        default = np.atleast_1d(np.array(default, float))
        kf = [(f, np.atleast_1d(np.array(p.get(ch, default), float)), e) for f, p, e in clip.keys]
        if clip.loop:
            # make sure the loop closes: append the first key at length
            if kf[-1][0] != clip.length:
                kf.append((clip.length, kf[0][1], kf[0][2]))
            else:
                kf[-1] = (clip.length, kf[0][1], kf[-1][2])
        vals = np.zeros((n, default.size))
        for f in range(n):
            # locate segment
            if f <= kf[0][0]:
                vals[f] = kf[0][1]
                continue
            if f >= kf[-1][0]:
                vals[f] = kf[-1][1]
                continue
            i = max(j for j in range(len(kf) - 1) if kf[j][0] <= f)
            f0, v0, _ = kf[i]
            f1, v1, e1 = kf[i + 1]
            t = (f - f0) / max(f1 - f0, 1e-6)
            if clip.spline and e1 not in ("hold", "snap", "back"):
                # Catmull-Rom through neighbours (cyclic for loops) - smooth arcs, no stops at keys
                if clip.loop:
                    m = len(kf) - 1
                    vm = kf[(i - 1) % m][1] if i > 0 else kf[m - 1][1]
                    vp = kf[(i + 2) % m][1] if i + 2 <= m else kf[(i + 2) % m][1]
                    fm = kf[i - 1][0] if i > 0 else kf[m - 1][0] - clip.length
                    fp = kf[i + 2][0] if i + 2 <= m else kf[(i + 2) % m][0] + clip.length
                else:
                    vm = kf[i - 1][1] if i > 0 else v0
                    vp = kf[i + 2][1] if i + 2 < len(kf) else v1
                    fm = kf[i - 1][0] if i > 0 else f0 - 1
                    fp = kf[i + 2][0] if i + 2 < len(kf) else f1 + 1
                m0 = (v1 - vm) / max(f1 - fm, 1e-6) * (f1 - f0)
                m1 = (vp - v0) / max(fp - f0, 1e-6) * (f1 - f0)
                t2, t3 = t * t, t * t * t
                vals[f] = (2 * t3 - 3 * t2 + 1) * v0 + (t3 - 2 * t2 + t) * m0 + (-2 * t3 + 3 * t2) * v1 + (t3 - t2) * m1
            else:
                k = ease(e1, t)
                vals[f] = v0 + (v1 - v0) * k
        out[ch] = vals
    return out


# ----------------------------------------------------------------------------------- secondary motion
def spring(driver, k=180.0, c=14.0, gain=1.0, loops=1):
    """Damped spring following -driver acceleration (lag & overshoot). driver: (n,) values."""
    n = len(driver)
    dt = 1.0 / FPS
    vel = np.gradient(driver) * FPS
    acc = np.gradient(vel) * FPS
    x, v = 0.0, 0.0
    res = np.zeros(n)
    for rep in range(loops):
        for f in range(n):
            for _ in range(4):
                a = -k * x - c * v - gain * acc[f]
                v += a * dt / 4
                x += v * dt / 4
            res[f] = x
    return res


def add_secondary(S, clip, style):
    """Ears, belly, tail follow-through. Mutates sample dict S."""
    n = clip.length + 1
    amt = clip.secondary * style.get("jiggle", 1.0)
    loops = 3 if clip.loop else 1
    z = S.get("hips_loc", np.zeros((n, 3)))[:, 2]
    head_p = sum(S.get(b, np.zeros((n, 3)))[:, 0] for b in ("hips", "spine", "chest", "neck", "head"))
    head_r = sum(S.get(b, np.zeros((n, 3)))[:, 2] for b in ("hips", "spine", "chest", "neck", "head"))
    hips_y = S.get("hips", np.zeros((n, 3)))[:, 1]
    # belly bounce (translation, metres) - lags the hips vertical motion
    bz = spring(z, k=260, c=10, gain=0.9 * amt, loops=loops)
    by = spring(head_p * 0.002, k=200, c=10, gain=0.5 * amt, loops=loops)
    S["belly_loc"] = np.stack([np.zeros(n), by, bz], axis=1) + S.get("belly_loc", np.zeros((n, 3)))
    # ears: lag head pitch/roll, flop with vertical bounce
    ep = spring(head_p, k=160, c=9, gain=0.5 * amt, loops=loops) + spring(z * 120, k=160, c=9, gain=0.6 * amt, loops=loops)
    er = spring(head_r, k=160, c=9, gain=0.5 * amt, loops=loops)
    for s, sg in (("L", 1), ("R", -1)):
        base = S.get(f"ear.{s}", np.zeros((n, 3)))
        S[f"ear.{s}"] = base + np.stack([np.clip(ep, -35, 35), np.zeros(n), np.clip(er * sg, -30, 30)], axis=1)
    # tail: lag hips yaw + bounce
    ty = spring(hips_y, k=120, c=7, gain=0.8 * amt, loops=loops)
    tp = spring(z * 150, k=120, c=7, gain=0.7 * amt, loops=loops)
    for b, g in (("tail", 1.0), ("tail2", 1.4)):
        base = S.get(b, np.zeros((n, 3)))
        S[b] = base + np.stack([np.clip(tp * g, -40, 40), np.clip(ty * g, -45, 45), np.zeros(n)], axis=1)
    if clip.loop:  # blend the end into the start so the seam never pops
        for ch in ("belly_loc", "ear.L", "ear.R", "tail", "tail2"):
            a = S[ch]
            w = np.clip((np.arange(n) - (n - 7)) / 6.0, 0, 1)[:, None]
            a[:] = a * (1 - w) + a[0][None] * w


# ----------------------------------------------------------------------------------- clip library
def library(style, P):
    """All clips for a character style. Values tuned on Bao (hip height 0.6 m) and scaled."""
    st = style
    big = st in ("boar",)
    lean = st in ("wolf",)
    old = st in ("elder",)
    civ = st in ("villager", "elder")
    sc = P["hip_z"] / 0.6  # translation scale
    A = 0.75 if big else 1.0  # amplitude

    RELAX = sym({"upper_arm.L": (6, 0, 44), "forearm.L": (-14, 0, -4), "hand.L": (0, 0, 6), "shoulder.L": (0, 0, 2),
                 "thigh.L": (0, 0, 1), "shin.L": (2, 0, 0), "foot.L": (-2, 0, 0), "spine": (2, 0, 0), "head": (-2, 0, 0)})
    if old:
        RELAX = merge(RELAX, {"spine": (14, 0, 0), "chest": (10, 0, 0), "neck": (-8, 0, 0), "head": (-12, 0, 0),
                              "upper_arm.R": (-20, 0, -30), "forearm.R": (-60, 0, 0), "hips_loc": (0, 0, -0.02 * sc)})
    if lean:
        RELAX = merge(RELAX, {"spine": (10, 0, 0), "chest": (6, 0, 0), "head": (-14, 0, 0), "hips_loc": (0, 0, -0.03 * sc),
                              "thigh.L": (-8, 0, 2), "shin.L": (14, 0, 0), "foot.L": (-6, 0, 0), "thigh.R": (-8, 0, -2),
                              "shin.R": (14, 0, 0), "foot.R": (-6, 0, 0),
                              "upper_arm.R": (-10, 0, -34), "forearm.R": (-40, 0, 0), "hand.R": (20, 0, 0)})
    if big:
        RELAX = merge(RELAX, {"spine": (6, 0, 0), "chest": (4, 0, 0), "head": (-10, 0, 0), "upper_arm.L": (4, 0, 34),
                              "upper_arm.R": (-10, 0, -32), "forearm.R": (-50, 0, 0), "hand.R": (10, 0, 0)})
    # combat guard: left foot forward, fists up
    GUARD = merge(RELAX, {
        "hips_loc": (0, 0, -0.07 * sc), "hips": (6, 22, 0), "spine": (6, -10, 0), "chest": (4, -10, 0), "neck": (0, -4, 0),
        "head": (-8, -6, 0),
        "thigh.L": (-34, -18, -12), "shin.L": (40, 0, 0), "foot.L": (-8, 10, 0),
        "thigh.R": (10, -22, 14), "shin.R": (30, 0, 0), "foot.R": (-28, 15, 0),
        "upper_arm.L": (-46, 10, 54), "forearm.L": (-92, 0, 10), "hand.L": (-10, 0, 0),
        "upper_arm.R": (-24, -10, -58), "forearm.R": (-118, 0, -10), "hand.R": (-10, 0, 0),
        "brow.L": (0, 0, -10), "brow.R": (0, 0, 10)})
    if big or lean:
        GUARD = merge(GUARD, {"upper_arm.R": (-60, -20, -40), "forearm.R": (-70, 0, 0), "hand.R": (30, 0, 0)})

    clips = []
    # ---------------------------------------------------------------- idle (moving hold, breathing, blinks)
    br = 1.0 if not big else 1.3
    idle_keys = [
        (0, merge(RELAX, {"chest": (RELAX.get("chest", (0, 0, 0))[0] + 0, 0, 0), "eyes": (1.0,)}), "smooth"),
        (22, merge(RELAX, {"chest": (RELAX.get("chest", (0, 0, 0))[0] - 3 * br, 2, 0), "hips_loc": (0, 0, RELAX.get("hips_loc", (0, 0, 0))[2] + 0.006 * sc),
                          "head": (RELAX["head"][0] - 3, 6, 1), "upper_arm.L": (4, 0, 41), "upper_arm.R": (4, 0, -41)}), "smooth"),
        (38, merge(RELAX, {"eyes": (1.0,)}), "smooth"),
        (40, merge(RELAX, {"eyes": (0.08,)}), "linear"),
        (43, merge(RELAX, {"eyes": (1.0,)}), "linear"),
        (60, merge(RELAX, {"chest": (RELAX.get("chest", (0, 0, 0))[0] - 2 * br, -3, 0), "head": (RELAX["head"][0] + 2, -8, -1),
                          "hips_loc": (0, 0, RELAX.get("hips_loc", (0, 0, 0))[2] + 0.004 * sc)}), "smooth"),
        (90, merge(RELAX, {"eyes": (1.0,)}), "smooth"),
    ]
    clips.append(Clip("idle", 90, idle_keys, loop=True, base=RELAX, spline=True))

    # ---------------------------------------------------------------- walk (contact / down / passing / up)
    wl = 32 if not big else 36
    if old:
        wl = 40
    sw = 26 * A if not old else 16
    def walk_pose(phase_flip, ph):
        # ph: 0 contact, 1 down, 2 passing, 3 up  (left leg forward at contact when not flipped)
        T = {
            0: {"thigh.L": (-sw, 0, 0), "shin.L": (6, 0, 0), "foot.L": (-14, 0, 0), "thigh.R": (sw * 0.8, 0, 0), "shin.R": (18, 0, 0), "foot.R": (12, 0, 0),
                "hips_loc": (0.012 * sc, 0, -0.004 * sc), "hips": (2, -6, -2), "chest": (0, 8, 1),
                "upper_arm.L": (sw * 0.9, 0, 42), "upper_arm.R": (-sw * 0.9, 0, -42), "forearm.R": (-30, 0, 0), "forearm.L": (-12, 0, 0)},
            1: {"thigh.L": (-sw * 0.7, 0, 0), "shin.L": (22, 0, 0), "foot.L": (-4, 0, 0), "thigh.R": (sw * 0.5, 0, 0), "shin.R": (36, 0, 0), "foot.R": (14, 0, 0),
                "hips_loc": (0.016 * sc, 0, -0.03 * sc), "hips": (3, -3, -3), "chest": (2, 4, 2),
                "upper_arm.L": (sw * 0.6, 0, 42), "upper_arm.R": (-sw * 0.6, 0, -42), "forearm.R": (-34, 0, 0)},
            2: {"thigh.L": (0, 0, 0), "shin.L": (6, 0, 0), "foot.L": (-4, 0, 0), "thigh.R": (-12, 0, 0), "shin.R": (52, 0, 0), "foot.R": (-8, 0, 0),
                "hips_loc": (0.01 * sc, 0, 0.004 * sc), "hips": (2, 0, -1), "chest": (0, 0, 1),
                "upper_arm.L": (0, 0, 43), "upper_arm.R": (0, 0, -43), "forearm.R": (-20, 0, 0)},
            3: {"thigh.L": (sw * 0.45, 0, 0), "shin.L": (6, 0, 0), "foot.L": (14, 0, 0), "thigh.R": (-sw * 0.85, 0, 0), "shin.R": (28, 0, 0), "foot.R": (-18, 0, 0),
                "hips_loc": (0.004 * sc, 0, 0.018 * sc), "hips": (1, 3, 0), "chest": (-1, -4, 0),
                "upper_arm.L": (-sw * 0.5, 0, 43), "upper_arm.R": (sw * 0.5, 0, -43), "forearm.L": (-26, 0, 0)},
        }[ph]
        T = merge(RELAX, {"head": (RELAX["head"][0] + (2 if ph == 1 else 0), 0, 0)}, T)
        return swap(T) if phase_flip else T
    q = wl // 8
    wk = []
    for i in range(8):
        wk.append((i * q, walk_pose(i >= 4, i % 4), "smooth"))
    clips.append(Clip("walk", wl, wk, loop=True, base=RELAX, events=[{"f": 0, "type": "step"}, {"f": wl // 2, "type": "step"}]))

    # ---------------------------------------------------------------- run (with flight phase)
    rl = 20 if not big else 24
    rs = 48 * A
    def run_pose(flip, ph):
        T = {
            0: {"thigh.L": (-rs * 0.8, 0, 0), "shin.L": (14, 0, 0), "foot.L": (-10, 0, 0), "thigh.R": (rs * 0.6, 0, 0), "shin.R": (50, 0, 0), "foot.R": (20, 0, 0),
                "hips_loc": (0.015 * sc, 0, -0.03 * sc)},
            1: {"thigh.L": (-rs * 0.3, 0, 0), "shin.L": (40, 0, 0), "foot.L": (0, 0, 0), "thigh.R": (rs * 0.2, 0, 0), "shin.R": (96, 0, 0), "foot.R": (10, 0, 0),
                "hips_loc": (0.02 * sc, 0, -0.06 * sc)},
            2: {"thigh.L": (rs * 0.5, 0, 0), "shin.L": (30, 0, 0), "foot.L": (28, 0, 0), "thigh.R": (-rs * 0.7, 0, 0), "shin.R": (90, 0, 0), "foot.R": (-6, 0, 0),
                "hips_loc": (0.008 * sc, 0, 0.03 * sc)},
            3: {"thigh.L": (rs * 0.7, 0, 0), "shin.L": (70, 0, 0), "foot.L": (24, 0, 0), "thigh.R": (-rs * 0.95, 0, 0), "shin.R": (40, 0, 0), "foot.R": (-18, 0, 0),
                "hips_loc": (0.0, 0, 0.04 * sc)},
        }[ph]
        arm = {0: 1.0, 1: 0.6, 2: -0.2, 3: -0.8}[ph]
        T = merge(RELAX, {"hips": (12, -10 * arm, 0), "spine": (6, 0, 0), "chest": (4, 14 * arm, 0), "head": (-14, -6 * arm, 0),
                          "upper_arm.L": (40 * arm, 0, 36), "forearm.L": (-80, 0, 0), "hand.L": (-10, 0, 0),
                          "upper_arm.R": (-40 * arm, 0, -36), "forearm.R": (-80, 0, 0), "hand.R": (-10, 0, 0)}, T)
        if civ and not old:
            T = merge(T, {"upper_arm.L": (40 * arm, 0, 20), "upper_arm.R": (-40 * arm, 0, -20)})  # flappy panicked arms
        return swap(T) if flip else T
    rq = rl // 8
    rk = [(i * rq if i < 8 else rl, run_pose(i >= 4, i % 4), "smooth") for i in range(8)]
    rk = [(int(round(i * rl / 8)), run_pose(i >= 4, i % 4), "smooth") for i in range(8)]
    clips.append(Clip("run", rl, rk, loop=True, base=RELAX, events=[{"f": 0, "type": "step"}, {"f": rl // 2, "type": "step"}]))

    # ---------------------------------------------------------------- jump / air / fall / land
    CROUCH = merge(RELAX, {"hips_loc": (0, 0, -0.16 * sc), "hips": (18, 0, 0), "spine": (10, 0, 0), "head": (-18, 0, 0),
                           "thigh.L": (-60, 0, -6), "shin.L": (100, 0, 0), "foot.L": (-38, 0, 0), "thigh.R": (-60, 0, 6), "shin.R": (100, 0, 0), "foot.R": (-38, 0, 0),
                           "upper_arm.L": (40, 0, 30), "upper_arm.R": (40, 0, -30), "forearm.L": (-20, 0, 0), "forearm.R": (-20, 0, 0),
                           "brow.L": (0, 0, -8), "brow.R": (0, 0, 8)})
    STRETCH = merge(RELAX, {"hips_loc": (0, 0, 0.04 * sc), "hips": (-6, 0, 0), "spine": (-6, 0, 0), "head": (-10, 0, 0),
                            "thigh.L": (10, 0, 0), "shin.L": (20, 0, 0), "foot.L": (40, 0, 0), "thigh.R": (16, 0, 0), "shin.R": (30, 0, 0), "foot.R": (40, 0, 0),
                            "upper_arm.L": (-150, 0, 10), "upper_arm.R": (-150, 0, -10), "forearm.L": (-10, 0, 0), "forearm.R": (-10, 0, 0),
                            "eyes": (1.15,), "jaw": (12, 0, 0)})
    clips.append(Clip("jump_start", 8, [(0, RELAX, "smooth"), (4, CROUCH, "out"), (8, STRETCH, "snap")], base=RELAX))
    TUCK = merge(STRETCH, {"thigh.L": (-70, 0, -10), "shin.L": (110, 0, 0), "thigh.R": (-40, 0, 10), "shin.R": (90, 0, 0),
                           "upper_arm.L": (-110, 0, 30), "upper_arm.R": (-120, 0, -20), "forearm.L": (-40, 0, 0), "forearm.R": (-50, 0, 0),
                           "hips": (-4, 0, 0), "jaw": (6, 0, 0)})
    clips.append(Clip("jump_air", 16, [(0, TUCK, "smooth"), (8, merge(TUCK, {"upper_arm.L": (-90, 0, 40), "upper_arm.R": (-100, 0, -40),
                                                                           "thigh.L": (-50, 0, -10), "thigh.R": (-60, 0, 10)}), "smooth")], loop=True, base=RELAX))
    FALL = merge(RELAX, {"upper_arm.L": (-60, 0, -20), "upper_arm.R": (-60, 0, 20), "forearm.L": (-30, 0, 0), "forearm.R": (-30, 0, 0),
                         "thigh.L": (-30, 0, -8), "shin.L": (60, 0, 0), "thigh.R": (-10, 0, 8), "shin.R": (40, 0, 0), "hips": (-8, 0, 0),
                         "head": (8, 0, 0), "eyes": (1.2,), "jaw": (18, 0, 0), "brow.L": (0, 0, 14), "brow.R": (0, 0, -14)})
    clips.append(Clip("fall", 16, [(0, FALL, "smooth"), (8, merge(FALL, {"upper_arm.L": (-80, 0, -40), "upper_arm.R": (-40, 0, 0),
                                                                       "thigh.L": (-10, 0, 0), "thigh.R": (-30, 0, 0)}), "smooth")], loop=True, base=RELAX))
    LANDSQ = merge(CROUCH, {"hips_loc": (0, 0, -0.2 * sc), "upper_arm.L": (-20, 0, 10), "upper_arm.R": (-20, 0, -10), "eyes": (0.6,)})
    clips.append(Clip("land", 12, [(0, FALL, "linear"), (3, LANDSQ, "snap"), (12, RELAX, "smooth")], base=RELAX,
                      events=[{"f": 1, "type": "land"}], secondary=1.6))

    # ---------------------------------------------------------------- combat stance + dodge + block + hits
    clips.append(Clip("guard", 30, [(0, GUARD, "smooth"), (15, merge(GUARD, {"hips_loc": (0, 0, -0.085 * sc), "chest": (6, -8, 0)}), "smooth")],
                      loop=True, base=GUARD))
    BALL = merge(CROUCH, {"thigh.L": (-120, 0, -10), "shin.L": (130, 0, 0), "thigh.R": (-120, 0, 10), "shin.R": (130, 0, 0),
                          "upper_arm.L": (-70, 0, 50), "upper_arm.R": (-70, 0, -50), "forearm.L": (-110, 0, 0), "forearm.R": (-110, 0, 0),
                          "spine": (30, 0, 0), "chest": (25, 0, 0), "head": (30, 0, 0), "eyes": (0.1,)})
    dodge = [(0, GUARD, "smooth"),
             (3, merge(BALL, {"hips": (60, 0, 0), "hips_loc": (0, 0, -0.25 * sc)}), "out"),
             (7, merge(BALL, {"hips": (180, 0, 0), "hips_loc": (0, 0, -0.18 * sc)}), "linear"),
             (11, merge(BALL, {"hips": (300, 0, 0), "hips_loc": (0, 0, -0.26 * sc)}), "linear"),
             (14, merge(CROUCH, {"hips": (360, 0, 0)}), "out"),
             (20, merge(GUARD, {"hips": (360 + GUARD["hips"][0], GUARD["hips"][1], 0)}), "smooth")]
    clips.append(Clip("dodge", 20, dodge, base=GUARD, events=[{"f": 12, "type": "land"}], secondary=1.4))
    BLOCK = merge(GUARD, {"hips_loc": (0, 0, -0.1 * sc), "hips": (8, 6, 0), "chest": (10, 0, 0), "head": (6, 0, 0),
                          "upper_arm.L": (-70, -10, 50), "forearm.L": (-110, -20, 30), "upper_arm.R": (-70, 10, -50), "forearm.R": (-110, 20, -30),
                          "brow.L": (0, 0, -14), "brow.R": (0, 0, 14), "eyes": (0.75,)})
    clips.append(Clip("block", 20, [(0, BLOCK, "smooth"), (10, merge(BLOCK, {"hips_loc": (0, 0, -0.11 * sc)}), "smooth")], loop=True, base=BLOCK))
    clips.append(Clip("block_hit", 10, [(0, BLOCK, "linear"), (2, merge(BLOCK, {"hips": (-6, 6, 0), "chest": (-6, 0, 0), "head": (-10, 0, 0), "hips_loc": (0, 0.03, -0.1 * sc)}), "snap"),
                                        (10, BLOCK, "smooth")], base=BLOCK, secondary=1.5))
    HIT = merge(GUARD, {"hips": (-10, 10, 4), "spine": (-14, 0, 0), "chest": (-12, 6, 0), "head": (-24, 10, 6), "hips_loc": (0, 0.05, -0.04 * sc),
                        "upper_arm.L": (-10, 0, 20), "upper_arm.R": (-20, 0, -20), "forearm.L": (-30, 0, 0), "forearm.R": (-40, 0, 0),
                        "eyes": (1.25,), "jaw": (20, 0, 0), "brow.L": (0, 0, 18), "brow.R": (0, 0, -18)})
    clips.append(Clip("hit", 14, [(0, GUARD, "linear"), (2, HIT, "snap"), (6, merge(HIT, {"head": (-16, 6, 4)}), "smooth"), (14, GUARD, "smooth")],
                      base=GUARD, secondary=1.8))
    HIT2 = swap(HIT)
    clips.append(Clip("hit2", 14, [(0, GUARD, "linear"), (2, HIT2, "snap"), (14, GUARD, "smooth")], base=GUARD, secondary=1.8))
    # knockdown: thrown back, bounce, lie, get up
    AIRBACK = merge(HIT, {"hips_loc": (0, 0.1, 0.1 * sc), "hips": (-40, 0, 0), "thigh.L": (-50, 0, -10), "thigh.R": (-30, 0, 10), "shin.L": (60, 0, 0),
                          "shin.R": (40, 0, 0), "upper_arm.L": (-120, 0, -10), "upper_arm.R": (-110, 0, 10)})
    LIE = merge(RELAX, {"hips_loc": (0, 0.3 * sc, -(P["hip_z"] - 0.2 * sc)), "hips": (-88, 0, 0), "head": (6, 10, 0),
                        "thigh.L": (-40, 0, -12), "shin.L": (30, 0, 0), "thigh.R": (-10, 0, 10), "shin.R": (10, 0, 0),
                        "upper_arm.L": (-60, 0, -30), "upper_arm.R": (-40, 0, 20), "forearm.L": (-20, 0, 0), "eyes": (0.35,), "jaw": (10, 0, 0)})
    SIT = merge(CROUCH, {"hips_loc": (0, 0.12 * sc, -(P["hip_z"] - 0.28 * sc)), "hips": (-30, 0, 0), "spine": (30, 0, 0), "head": (10, 0, 0),
                         "thigh.L": (-90, 0, -10), "shin.L": (110, 0, 0), "thigh.R": (-70, 0, 10), "shin.R": (70, 0, 0),
                         "upper_arm.L": (40, 0, 20), "upper_arm.R": (40, 0, -20), "eyes": (0.8,)})
    clips.append(Clip("knockdown", 60, [(0, GUARD, "linear"), (3, HIT, "snap"), (9, AIRBACK, "out"), (15, LIE, "in"),
                                         (19, merge(LIE, {"hips_loc": (0, 0.3 * sc, -(P["hip_z"] - 0.28 * sc)), "hips": (-80, 0, 0)}), "out"),
                                         (23, LIE, "in"), (36, LIE, "smooth"), (44, SIT, "smooth"), (52, CROUCH, "smooth"), (60, GUARD, "smooth")],
                      base=GUARD, events=[{"f": 15, "type": "land"}, {"f": 23, "type": "land"}], secondary=2.0))
    DEAD = merge(LIE, {"eyes": (0.05,), "jaw": (14, 0, 0), "head": (10, 30, 0), "upper_arm.L": (-90, 0, -50), "upper_arm.R": (-30, 0, 40)})
    clips.append(Clip("death", 40, [(0, GUARD, "linear"), (3, HIT, "snap"), (10, AIRBACK, "out"), (17, DEAD, "in"),
                                     (21, merge(DEAD, {"hips_loc": (0, 0.3 * sc, -(P["hip_z"] - 0.27 * sc))}), "out"), (25, DEAD, "in"), (40, DEAD, "smooth")],
                      base=GUARD, events=[{"f": 17, "type": "land"}], secondary=2.0))

    # ---------------------------------------------------------------- talk / wave / celebrate / interact
    talk = []
    for i, f in enumerate(range(0, 61, 6)):
        j = (0, 16, 4, 20, 2, 12, 22, 3, 14, 6, 0)[i]
        g = math.sin(i * 1.3)
        talk.append((f, merge(RELAX, {"jaw": (j, 0, 0), "head": (RELAX["head"][0] - 4 * g, 6 * g, 3 * g), "upper_arm.R": (-30 - 15 * g, 0, -30),
                                      "forearm.R": (-70 - 20 * g, 0, 0), "hand.R": (-20, 0, 10 * g), "brow.L": (0, 0, 6 * g), "brow.R": (0, 0, -6 * g),
                                      "chest": (-2, 4 * g, 0)}), "smooth"))
    clips.append(Clip("talk", 60, talk, loop=True, base=RELAX))
    WAVE_UP = merge(RELAX, {"upper_arm.R": (-20, 0, -150), "forearm.R": (-30, 0, 0), "head": (-6, -8, -6), "chest": (0, -6, -4), "eyes": (0.5,)})
    clips.append(Clip("wave", 40, [(0, RELAX, "smooth"), (8, WAVE_UP, "back")] +
                      [(8 + i * 6, merge(WAVE_UP, {"forearm.R": (-30, 0, 30 if i % 2 else -20)}), "smooth") for i in range(1, 5)] +
                      [(40, RELAX, "smooth")], base=RELAX))
    CHEER = merge(STRETCH, {"hips_loc": (0, 0, 0.12 * sc), "eyes": (0.4,), "jaw": (20, 0, 0), "brow.L": (0, 0, 12), "brow.R": (0, 0, -12)})
    clips.append(Clip("celebrate", 48, [(0, RELAX, "smooth"), (6, CROUCH, "out"), (12, CHEER, "back"), (18, merge(CROUCH, {"hips_loc": (0, 0, -0.12 * sc)}), "in"),
                                        (24, CHEER, "back"), (30, merge(CROUCH, {"hips_loc": (0, 0, -0.1 * sc)}), "in"), (40, merge(RELAX, {"eyes": (0.4,)}), "smooth"),
                                        (48, RELAX, "smooth")], base=RELAX, secondary=2.0, events=[{"f": 18, "type": "land"}, {"f": 30, "type": "land"}]))
    PICK = merge(CROUCH, {"upper_arm.L": (-50, 0, 30), "upper_arm.R": (-50, 0, -30), "forearm.L": (-30, 0, 0), "forearm.R": (-30, 0, 0), "spine": (30, 0, 0)})
    clips.append(Clip("interact", 24, [(0, RELAX, "smooth"), (10, PICK, "smooth"), (14, PICK, "smooth"), (24, RELAX, "smooth")], base=RELAX,
                      events=[{"f": 12, "type": "interact"}]))

    # ---------------------------------------------------------------- style-specific combat sets
    if st == "hero":
        clips += hero_combat(GUARD, RELAX, CROUCH, STRETCH, sc)
    elif st == "wolf":
        clips += wolf_combat(GUARD, RELAX, sc)
    elif st == "boar":
        clips += boar_combat(GUARD, RELAX, CROUCH, sc)
    elif st == "villager":
        COWER = merge(CROUCH, {"upper_arm.L": (-80, 0, 40), "upper_arm.R": (-80, 0, -40), "forearm.L": (-120, 0, 30), "forearm.R": (-120, 0, -30),
                               "head": (20, 0, 0), "eyes": (0.2,), "brow.L": (0, 0, 20), "brow.R": (0, 0, -20)})
        clips.append(Clip("cower", 24, [(0, COWER, "smooth"), (6, merge(COWER, {"hips": (18, 4, 3)}), "smooth"),
                                         (12, merge(COWER, {"hips": (18, -4, -3)}), "smooth"), (18, merge(COWER, {"hips": (18, 4, 3)}), "smooth")],
                          loop=True, base=COWER))
    elif st == "elder":
        DEMO = merge(GUARD, {"upper_arm.L": (-80, 30, 40), "forearm.L": (-20, 0, 0), "hand.L": (-60, 0, 0), "head": (-10, -10, 0)})
        clips.append(Clip("demo", 60, [(0, RELAX, "smooth"), (12, DEMO, "out"), (30, merge(DEMO, {"hips": (6, -20, 0), "upper_arm.L": (-90, -10, 20)}), "smooth"),
                                        (44, DEMO, "smooth"), (60, RELAX, "smooth")], base=RELAX))
    return clips


def hero_combat(GUARD, RELAX, CROUCH, STRETCH, sc):
    C = []
    ANGRY = {"brow.L": (0, 0, -16), "brow.R": (0, 0, 16), "eyes": (0.85,)}
    # attack 1: lead jab (left)
    JAB_W = merge(GUARD, ANGRY, {"hips": (6, 30, 0), "chest": (4, -2, 0), "upper_arm.L": (-40, 18, 58), "forearm.L": (-110, 0, 10)})
    JAB = merge(GUARD, ANGRY, {"hips_loc": (0, -0.06 * sc, -0.08 * sc), "hips": (8, 0, 0), "spine": (8, -14, 0), "chest": (6, -18, 0), "head": (-10, 10, 0),
                               "thigh.L": (-44, -18, -12), "shin.L": (40, 0, 0),
                               "upper_arm.L": (-92, 10, 14), "forearm.L": (-6, 0, 0), "hand.L": (-12, 0, 0), "shoulder.L": (0, 12, 0), "jaw": (8, 0, 0)})
    C.append(Clip("attack1", 16, [(0, GUARD, "linear"), (3, JAB_W, "out"), (6, JAB, "snap"), (9, merge(JAB, {"forearm.L": (-14, 0, 0)}), "smooth"),
                                  (16, GUARD, "smooth")], base=GUARD, events=[{"f": 6, "type": "hit", "bone": "hand.L"}, {"f": 3, "type": "whoosh"}]))
    # attack 2: rear cross (right) with hip twist
    CROSS_W = merge(GUARD, ANGRY, {"hips": (6, 34, 0), "chest": (4, 16, 0), "upper_arm.R": (-20, -6, -60), "forearm.R": (-125, 0, -10)})
    CROSS = merge(GUARD, ANGRY, {"hips_loc": (0, -0.1 * sc, -0.1 * sc), "hips": (10, -14, 0), "spine": (8, -14, 0), "chest": (8, -26, 0), "head": (-10, 22, 0),
                                 "thigh.L": (-50, -18, -12), "shin.L": (50, 0, 0), "thigh.R": (24, -26, 14), "shin.R": (16, 0, 0), "foot.R": (-30, 20, 0),
                                 "upper_arm.R": (-94, -14, -8), "forearm.R": (-4, 0, 0), "hand.R": (-14, 0, 0), "shoulder.R": (0, -14, 0),
                                 "upper_arm.L": (-30, 10, 60), "forearm.L": (-120, 0, 10), "jaw": (10, 0, 0)})
    C.append(Clip("attack2", 18, [(0, GUARD, "linear"), (4, CROSS_W, "out"), (8, CROSS, "snap"), (11, merge(CROSS, {"chest": (8, -22, 0)}), "smooth"),
                                  (18, GUARD, "smooth")], base=GUARD, events=[{"f": 8, "type": "hit", "bone": "hand.R"}, {"f": 5, "type": "whoosh"}]))
    # attack 3: belly bounce (comedic, original) - lean back, then thrust belly forward
    BB_W = merge(GUARD, {"hips_loc": (0, 0.06 * sc, -0.04 * sc), "hips": (-10, 0, 0), "spine": (-16, 0, 0), "chest": (-14, 0, 0), "head": (6, 0, 0),
                         "upper_arm.L": (30, 0, 30), "upper_arm.R": (30, 0, -30), "forearm.L": (-30, 0, 0), "forearm.R": (-30, 0, 0),
                         "eyes": (0.4,), "brow.L": (0, 0, 10), "brow.R": (0, 0, -10)})
    BB = merge(GUARD, {"hips_loc": (0, -0.16 * sc, -0.02 * sc), "hips": (-18, 0, 0), "spine": (-20, 0, 0), "chest": (-6, 0, 0), "head": (10, 0, 0),
                       "thigh.L": (-50, -10, -8), "shin.L": (30, 0, 0), "thigh.R": (30, 10, 8), "shin.R": (10, 0, 0), "foot.R": (-20, 0, 0),
                       "upper_arm.L": (60, 0, 26), "upper_arm.R": (60, 0, -26), "forearm.L": (-10, 0, 0), "forearm.R": (-10, 0, 0),
                       "eyes": (0.1,), "jaw": (16, 0, 0), "belly_loc": (0, -0.06, 0)})
    C.append(Clip("attack3", 22, [(0, GUARD, "linear"), (6, BB_W, "out"), (10, BB, "snap"), (13, merge(BB, {"belly_loc": (0, -0.03, 0)}), "smooth"),
                                  (22, GUARD, "smooth")], base=GUARD, secondary=2.2,
                  events=[{"f": 10, "type": "hit", "bone": "belly"}, {"f": 8, "type": "whoosh"}]))
    # attack 4 (finisher): leaping double-palm slam
    LEAP = merge(STRETCH, ANGRY, {"hips_loc": (0, -0.1 * sc, 0.32 * sc), "upper_arm.L": (-170, 0, 20), "upper_arm.R": (-170, 0, -20),
                                  "forearm.L": (-30, 0, 0), "forearm.R": (-30, 0, 0), "thigh.L": (-60, 0, -10), "shin.L": (100, 0, 0), "thigh.R": (-40, 0, 10), "shin.R": (90, 0, 0)})
    SLAM = merge(CROUCH, ANGRY, {"hips_loc": (0, -0.22 * sc, -0.2 * sc), "hips": (30, 0, 0), "spine": (20, 0, 0), "head": (-30, 0, 0),
                                 "upper_arm.L": (-70, 0, 40), "upper_arm.R": (-70, 0, -40), "forearm.L": (-10, 0, 0), "forearm.R": (-10, 0, 0),
                                 "hand.L": (-60, 0, 0), "hand.R": (-60, 0, 0), "jaw": (22, 0, 0)})
    C.append(Clip("attack4", 30, [(0, GUARD, "linear"), (5, CROUCH, "out"), (11, LEAP, "out"), (15, SLAM, "in"), (19, merge(SLAM, {"hips_loc": (0, -0.22 * sc, -0.17 * sc)}), "smooth"),
                                  (30, GUARD, "smooth")], base=GUARD, secondary=1.8,
                  events=[{"f": 15, "type": "hit", "bone": "hand.L"}, {"f": 15, "type": "shake"}, {"f": 11, "type": "whoosh"}]))
    # heavy: Mountain Palm (charge, then double palm thrust)
    CHARGE = merge(GUARD, ANGRY, {"hips_loc": (0, 0.05 * sc, -0.16 * sc), "hips": (10, 40, 0), "chest": (4, 30, 0), "head": (-6, -30, 0),
                                  "thigh.L": (-50, -20, -16), "shin.L": (70, 0, 0), "thigh.R": (10, -20, 16), "shin.R": (60, 0, 0),
                                  "upper_arm.L": (40, 20, 50), "upper_arm.R": (50, -10, -40), "forearm.L": (-90, 0, 0), "forearm.R": (-100, 0, 0),
                                  "hand.L": (-50, 0, 0), "hand.R": (-50, 0, 0), "eyes": (0.6,)})
    PALM = merge(GUARD, ANGRY, {"hips_loc": (0, -0.14 * sc, -0.13 * sc), "hips": (12, -6, 0), "spine": (10, -6, 0), "chest": (6, -6, 0), "head": (-14, 6, 0),
                                "thigh.L": (-60, -20, -16), "shin.L": (62, 0, 0), "thigh.R": (30, -20, 16), "shin.R": (14, 0, 0), "foot.R": (-30, 0, 0),
                                "upper_arm.L": (-96, -6, 30), "upper_arm.R": (-96, 6, -30), "forearm.L": (-2, 0, 0), "forearm.R": (-2, 0, 0),
                                "hand.L": (-70, 0, 0), "hand.R": (-70, 0, 0), "jaw": (18, 0, 0), "eyes": (1.1,)})
    C.append(Clip("heavy", 34, [(0, GUARD, "linear"), (10, CHARGE, "out"), (13, merge(CHARGE, {"hips_loc": (0, 0.06 * sc, -0.17 * sc)}), "smooth"),
                                (16, PALM, "snap"), (22, merge(PALM, {"hips_loc": (0, -0.12 * sc, -0.12 * sc)}), "smooth"), (34, GUARD, "smooth")],
                  base=GUARD, secondary=1.5, events=[{"f": 16, "type": "hit", "bone": "hand.R"}, {"f": 16, "type": "shake"}, {"f": 13, "type": "whoosh"}]))
    # aerial dive + ground slam
    DIVE = merge(STRETCH, ANGRY, {"hips": (40, 0, 0), "spine": (20, 0, 0), "head": (-40, 0, 0), "upper_arm.L": (-60, 0, 60), "upper_arm.R": (-60, 0, -60),
                                  "thigh.L": (-90, 0, -20), "shin.L": (120, 0, 0), "thigh.R": (-90, 0, 20), "shin.R": (120, 0, 0), "belly_loc": (0, -0.03, 0)})
    C.append(Clip("air_slam", 12, [(0, TUCK_POSE(STRETCH), "linear"), (6, DIVE, "out"), (12, DIVE, "smooth")], base=GUARD))
    BOOM = merge(CROUCH, ANGRY, {"hips_loc": (0, 0, -0.24 * sc), "hips": (20, 0, 0), "upper_arm.L": (-40, 0, -10), "upper_arm.R": (-40, 0, 10),
                                 "forearm.L": (-10, 0, 0), "forearm.R": (-10, 0, 0), "eyes": (0.2,), "jaw": (24, 0, 0)})
    C.append(Clip("slam_land", 24, [(0, DIVE, "linear"), (2, BOOM, "snap"), (10, BOOM, "smooth"), (24, GUARD, "smooth")], base=GUARD, secondary=2.4,
                  events=[{"f": 1, "type": "hit", "bone": "hips"}, {"f": 1, "type": "shake"}, {"f": 1, "type": "land"}]))
    # special 1: whirlwind kick (360 spin, leg extended)
    KICK = merge(GUARD, ANGRY, {"hips_loc": (0, 0, 0.0), "hips": (-6, 0, 18), "spine": (-4, 0, -20), "chest": (0, 0, -12), "head": (0, 0, -10),
                                "thigh.L": (-20, 0, -80), "shin.L": (6, 0, 0), "foot.L": (30, 0, 0), "thigh.R": (-10, 0, 6), "shin.R": (24, 0, 0),
                                "upper_arm.L": (-10, 0, -20), "upper_arm.R": (-10, 0, 30), "forearm.L": (-20, 0, 0), "forearm.R": (-20, 0, 0)})
    spin = [(0, GUARD, "linear"), (6, merge(CROUCH, ANGRY, {"hips": (10, 40, 0)}), "out")]
    for i, f in enumerate(range(9, 26, 4)):
        spin.append((f, merge(KICK, {"hips": (-6, 40 - (i + 1) * 90, 18), "hips_loc": (0, 0, 0.12 * sc * math.sin(i / 4 * math.pi))}), "linear"))
    spin.append((32, merge(CROUCH, {"hips": (10, -360 + 22, 0)}), "out"))
    spin.append((40, merge(GUARD, {"hips": (6, -360 + 22, 0)}), "smooth"))
    C.append(Clip("special_spin", 40, spin, base=GUARD, secondary=1.6,
                  events=[{"f": 11, "type": "hit", "bone": "foot.L"}, {"f": 17, "type": "hit", "bone": "foot.L"},
                          {"f": 23, "type": "hit", "bone": "foot.L"}, {"f": 9, "type": "whoosh"}, {"f": 17, "type": "whoosh"}]))
    # special 2: Thunder Palm chi blast (gather, push)
    GATHER = merge(CROUCH, ANGRY, {"hips_loc": (0, 0.03 * sc, -0.14 * sc), "upper_arm.L": (30, 30, 50), "upper_arm.R": (30, -30, -50),
                                   "forearm.L": (-110, 0, 30), "forearm.R": (-110, 0, -30), "hand.L": (0, 0, 40), "hand.R": (0, 0, -40),
                                   "head": (-10, 0, 0), "eyes": (0.1,), "spine": (2, 0, 0)})
    PUSH = merge(PALM, {"thigh.L": (-56, -10, -14), "thigh.R": (34, -10, 14), "eyes": (1.2,), "jaw": (26, 0, 0)})
    C.append(Clip("special_blast", 40, [(0, GUARD, "linear"), (8, GATHER, "out"), (16, merge(GATHER, {"hips_loc": (0, 0.03 * sc, -0.16 * sc), "chest": (-6, 0, 0)}), "smooth"),
                                        (20, PUSH, "snap"), (28, merge(PUSH, {"hips_loc": (0, -0.12 * sc, -0.1 * sc)}), "smooth"), (40, GUARD, "smooth")],
                  base=GUARD, secondary=1.5, events=[{"f": 20, "type": "blast", "bone": "hand.R"}, {"f": 20, "type": "shake"}]))
    # taunt: belly drum
    drum = [(0, RELAX, "smooth")]
    for i, f in enumerate(range(6, 37, 5)):
        L = i % 2 == 0
        drum.append((f, merge(RELAX, {"upper_arm.L": (-30 if L else -10, 0, 30), "forearm.L": (-80 if L else -40, 0, 0),
                                      "upper_arm.R": (-10 if L else -30, 0, -30), "forearm.R": (-40 if L else -80, 0, 0),
                                      "eyes": (0.4,), "jaw": (14, 0, 0), "hips": (-4, 0, 0), "head": (-10, 8 if L else -8, 0),
                                      "belly_loc": (0, -0.02 if L else 0.01, 0)}), "snap"))
    drum.append((44, RELAX, "smooth"))
    C.append(Clip("taunt", 44, drum, base=RELAX, secondary=2.0, events=[{"f": f, "type": "drum"} for f in range(6, 37, 5)]))
    return C


def TUCK_POSE(STRETCH):
    return merge(STRETCH, {"thigh.L": (-80, 0, -10), "shin.L": (110, 0, 0), "thigh.R": (-80, 0, 10), "shin.R": (110, 0, 0)})


def wolf_combat(GUARD, RELAX, sc):
    C = []
    ANGRY = {"brow.L": (0, 0, -20), "brow.R": (0, 0, 20), "eyes": (0.8,), "jaw": (10, 0, 0)}
    RAISE = merge(GUARD, ANGRY, {"hips": (-4, 30, 0), "chest": (-10, 20, 0), "head": (-6, -20, 0), "hips_loc": (0, 0.04 * sc, -0.04 * sc),
                                 "upper_arm.R": (-150, -10, -40), "forearm.R": (-60, 0, 0), "hand.R": (40, 0, 0),
                                 "upper_arm.L": (-40, 0, 60), "forearm.L": (-40, 0, 0)})
    SLASH = merge(GUARD, ANGRY, {"hips": (14, -20, 0), "spine": (14, -10, 0), "chest": (10, -16, 0), "head": (-16, 20, 0),
                                 "hips_loc": (0, -0.12 * sc, -0.12 * sc), "thigh.L": (-50, -14, -10), "shin.L": (50, 0, 0),
                                 "upper_arm.R": (-60, 0, -10), "forearm.R": (-10, 0, 0), "hand.R": (60, 0, 0), "jaw": (20, 0, 0)})
    C.append(Clip("attack1", 32, [(0, GUARD, "linear"), (14, RAISE, "out"), (17, SLASH, "snap"), (23, SLASH, "smooth"), (32, GUARD, "smooth")],
                  base=GUARD, events=[{"f": 17, "type": "hit", "bone": "hand.R"}, {"f": 15, "type": "whoosh"}, {"f": 2, "type": "telegraph"}]))
    COIL = merge(GUARD, ANGRY, {"hips_loc": (0, 0.08 * sc, -0.14 * sc), "hips": (16, 20, 0), "chest": (10, 10, 0), "upper_arm.R": (20, 0, -50), "forearm.R": (-110, 0, 0),
                                "hand.R": (-20, 0, 0)})
    LUNGE = merge(GUARD, ANGRY, {"hips_loc": (0, -0.3 * sc, -0.16 * sc), "hips": (20, -10, 0), "spine": (10, -10, 0), "head": (-24, 10, 0),
                                 "thigh.L": (-70, -10, -8), "shin.L": (70, 0, 0), "thigh.R": (40, -10, 10), "shin.R": (10, 0, 0), "foot.R": (-30, 0, 0),
                                 "upper_arm.R": (-90, 0, -14), "forearm.R": (-4, 0, 0), "hand.R": (-60, 0, 0), "jaw": (22, 0, 0)})
    C.append(Clip("attack2", 30, [(0, GUARD, "linear"), (12, COIL, "out"), (15, LUNGE, "snap"), (21, LUNGE, "smooth"), (30, GUARD, "smooth")],
                  base=GUARD, events=[{"f": 15, "type": "hit", "bone": "hand.R"}, {"f": 13, "type": "whoosh"}, {"f": 2, "type": "telegraph"}]))
    THROW_W = merge(GUARD, ANGRY, {"hips": (-6, 36, 0), "chest": (-6, 24, 0), "upper_arm.R": (-120, -40, -60), "forearm.R": (-90, 0, 0)})
    THROW = merge(GUARD, ANGRY, {"hips": (10, -20, 0), "chest": (10, -24, 0), "upper_arm.R": (-80, 20, -10), "forearm.R": (-6, 0, 0), "hand.R": (30, 0, 0)})
    C.append(Clip("throw", 26, [(0, GUARD, "linear"), (10, THROW_W, "out"), (13, THROW, "snap"), (26, GUARD, "smooth")], base=GUARD,
                  events=[{"f": 13, "type": "throw", "bone": "hand.R"}, {"f": 2, "type": "telegraph"}]))
    HOWL = merge(RELAX, {"hips": (-6, 0, 0), "spine": (-10, 0, 0), "chest": (-14, 0, 0), "neck": (-20, 0, 0), "head": (-30, 0, 0), "jaw": (30, 0, 0),
                         "eyes": (0.3,), "upper_arm.L": (20, 0, 30), "upper_arm.R": (20, 0, -30)})
    C.append(Clip("taunt", 40, [(0, RELAX, "smooth"), (10, HOWL, "out"), (30, merge(HOWL, {"head": (-34, 4, 0)}), "smooth"), (40, RELAX, "smooth")],
                  base=RELAX, events=[{"f": 10, "type": "howl"}]))
    return C


def boar_combat(GUARD, RELAX, CROUCH, sc):
    C = []
    ANGRY = {"brow.L": (0, 0, -22), "brow.R": (0, 0, 22), "eyes": (0.75,), "jaw": (12, 0, 0)}
    WIND = merge(GUARD, ANGRY, {"hips": (-10, 10, 0), "spine": (-12, 0, 0), "chest": (-16, 6, 0), "head": (-10, 0, 0),
                                "hips_loc": (0, 0.05 * sc, -0.02 * sc), "upper_arm.R": (-170, 0, -20), "forearm.R": (-50, 0, 0), "hand.R": (30, 0, 0),
                                "upper_arm.L": (-150, 0, 20), "forearm.L": (-60, 0, 0)})
    SMASH = merge(GUARD, ANGRY, {"hips": (24, 0, 0), "spine": (20, 0, 0), "chest": (14, 0, 0), "head": (-24, 0, 0),
                                 "hips_loc": (0, -0.12 * sc, -0.18 * sc), "thigh.L": (-60, -14, -14), "shin.L": (60, 0, 0),
                                 "upper_arm.R": (-40, 0, -10), "forearm.R": (-10, 0, 0), "hand.R": (70, 0, 0),
                                 "upper_arm.L": (-40, 0, 10), "forearm.L": (-10, 0, 0), "jaw": (26, 0, 0)})
    C.append(Clip("attack1", 44, [(0, GUARD, "linear"), (20, WIND, "out"), (24, SMASH, "in"), (32, SMASH, "smooth"), (44, GUARD, "smooth")],
                  base=GUARD, secondary=1.6, events=[{"f": 24, "type": "hit", "bone": "hand.R"}, {"f": 24, "type": "shake"},
                                                     {"f": 21, "type": "whoosh"}, {"f": 2, "type": "telegraph"}]))
    SWEEP_W = merge(GUARD, ANGRY, {"hips": (4, 50, 0), "chest": (2, 30, 0), "upper_arm.R": (-60, -60, -70), "forearm.R": (-30, 0, 0)})
    SWEEP = merge(GUARD, ANGRY, {"hips": (10, -50, 0), "chest": (8, -30, 0), "upper_arm.R": (-70, 60, -50), "forearm.R": (-10, 0, 0), "hand.R": (40, 0, 0),
                                 "hips_loc": (0, -0.05 * sc, -0.12 * sc)})
    C.append(Clip("attack2", 38, [(0, GUARD, "linear"), (16, SWEEP_W, "out"), (21, SWEEP, "snap"), (28, SWEEP, "smooth"), (38, GUARD, "smooth")],
                  base=GUARD, events=[{"f": 20, "type": "hit", "bone": "hand.R"}, {"f": 18, "type": "whoosh"}, {"f": 2, "type": "telegraph"}]))
    STOMP_UP = merge(GUARD, ANGRY, {"thigh.L": (-90, 0, -10), "shin.L": (90, 0, 0), "hips": (-10, 0, 8), "chest": (-10, 0, 0),
                                    "upper_arm.L": (-120, 0, 50), "upper_arm.R": (-120, 0, -50), "hips_loc": (0, 0, 0.06 * sc)})
    STOMP = merge(CROUCH, ANGRY, {"hips_loc": (0, 0, -0.2 * sc), "upper_arm.L": (-20, 0, 60), "upper_arm.R": (-20, 0, -60), "jaw": (30, 0, 0)})
    C.append(Clip("stomp", 50, [(0, GUARD, "linear"), (24, STOMP_UP, "out"), (29, STOMP, "in"), (38, STOMP, "smooth"), (50, GUARD, "smooth")],
                  base=GUARD, secondary=2.0, events=[{"f": 29, "type": "hit", "bone": "foot.L"}, {"f": 29, "type": "shake"}, {"f": 29, "type": "land"},
                                                     {"f": 2, "type": "telegraph"}]))
    ROAR = merge(RELAX, ANGRY, {"hips": (-8, 0, 0), "spine": (-10, 0, 0), "chest": (-16, 0, 0), "head": (-20, 0, 0), "jaw": (40, 0, 0), "eyes": (1.1,),
                                "upper_arm.L": (-40, 0, -10), "upper_arm.R": (-40, 0, 10), "forearm.L": (-60, 0, 0), "forearm.R": (-60, 0, 0)})
    C.append(Clip("taunt", 50, [(0, RELAX, "smooth"), (12, ROAR, "back"), (38, merge(ROAR, {"head": (-22, 6, 0)}), "smooth"), (50, RELAX, "smooth")],
                  base=RELAX, secondary=1.5, events=[{"f": 12, "type": "roar"}, {"f": 12, "type": "shake"}]))
    return C


# ----------------------------------------------------------------------------------- write to Blender
def build_clips(rig, spec):
    import bpy
    from mathutils import Matrix, Quaternion
    from mathutils import Euler

    P = spec["P"]
    style = {"hero": {"jiggle": 1.3}, "boar": {"jiggle": 1.1}, "wolf": {"jiggle": 0.7}, "villager": {"jiggle": 0.9}, "elder": {"jiggle": 0.6}}[spec["style"]]
    clips = library(spec["style"], P)
    rest = {b.name: b.matrix_local.to_3x3() for b in rig.data.bones}
    parent = {b.name: (b.parent.name if b.parent else None) for b in rig.data.bones}
    # Arm chains are authored against a *hanging-arm* reference pose (rest is an A-pose for clean skinning):
    # A_ref = Ry(drop) * rest, so pitch about X is true shoulder/elbow/wrist flexion for any rest angle.
    drop = 85.0 - P.get("arm_angle", 40.0)
    out = {"hero": 12.0, "boar": 14.0, "wolf": 6.0, "villager": 8.0, "elder": 6.0}[spec["style"]]
    Aref = {}
    for bn, R in rest.items():
        if bn.split(".")[0] in ("upper_arm", "forearm", "hand"):
            sgn = 1.0 if bn.endswith(".L") else -1.0
            Aref[bn] = Euler((0, math.radians(sgn * drop), 0), "XYZ").to_matrix() @ R
        else:
            Aref[bn] = R
    def local_from_char(bn, qc):
        pn = parent[bn]
        if pn is None:
            return rest[bn].inverted() @ qc @ Aref[bn]
        return rest[bn].inverted() @ rest[pn] @ Aref[pn].inverted() @ qc @ Aref[bn]
    sc = P["hip_z"] / 0.6
    meta = {}
    rig.animation_data_create()
    for clip in clips:
        S = sample(clip)
        add_secondary(S, clip, style)
        for side, sg in (("L", 1.0), ("R", -1.0)):
            k = f"upper_arm.{side}"
            if k not in S:
                S[k] = np.zeros((clip.length + 1, 3))
            S[k][:, 2] -= sg * (drop + out)
        act = bpy.data.actions.new(clip.name)
        act.use_fake_user = True
        rig.animation_data.action = act
        n = clip.length + 1
        from bpy_extras import anim_utils
        slot = rig.animation_data.action_slot or act.slots.new(id_type="OBJECT", name=rig.name)
        rig.animation_data.action_slot = slot
        cb = anim_utils.action_ensure_channelbag_for_slot(act, slot)
        frames = np.arange(n, dtype=np.float32)
        for pb in rig.pose.bones:
            bn = pb.name
            if bn == "root":
                continue
            rot = S.get(bn)
            quats = np.zeros((n, 4))
            quats[:, 0] = 1.0
            if rot is not None:
                for f in range(n):
                    p, y, r = rot[f]
                    qc = (Euler((0, 0, math.radians(y)), "XYZ").to_matrix() @ Euler((0, math.radians(r), 0), "XYZ").to_matrix()
                          @ Euler((math.radians(p), 0, 0), "XYZ").to_matrix())
                    ql = local_from_char(bn, qc).to_quaternion()
                    if f and np.dot(quats[f - 1], ql) < 0:
                        ql = -ql
                    quats[f] = ql
            locs = None
            if bn == "hips" and "hips_loc" in S:
                locs = S["hips_loc"]
            if bn == "belly" and "belly_loc" in S:
                locs = S["belly_loc"] * sc
            if bn in ("brow.L", "brow.R") and "brow_up" in S:
                locs = np.stack([np.zeros(n), np.zeros(n), S["brow_up"][:, 0] * 0.01 * sc], axis=1)
            scales = None
            if bn in ("eye.L", "eye.R") and "eyes" in S:
                e = np.clip(S["eyes"][:, 0], 0.03, 1.5)
                # eye bone local Z is world up (align_roll up) -> squash Z to blink
                w = np.clip((e - 1.0) * 0.5 + 1.0, 0.9, 1.25)  # wide eyes widen a little
                scales = np.stack([w, w * 0 + 1.0, e], axis=1)
                scales[:, 1] = 1.0
            # write F-curves (quaternion every frame; translation/scale when present)
            dp = f'pose.bones["{bn}"]'
            if rot is None and Aref[bn] is not rest[bn] or (rot is None and parent[bn] and Aref[parent[bn]] is not rest[parent[bn]]):
                ql = local_from_char(bn, Matrix.Identity(3)).to_quaternion()
                quats[:] = np.array(ql)
                rot = True
            if rot is not None or bn in ("ear.L", "ear.R", "tail", "tail2"):
                for i in range(4):
                    fc = cb.fcurves.ensure(dp + ".rotation_quaternion", index=i, group_name=bn)
                    fc.keyframe_points.add(n)
                    fc.keyframe_points.foreach_set("co", np.stack([frames, quats[:, i].astype(np.float32)], 1).ravel())
                    fc.keyframe_points.foreach_set("interpolation", np.full(n, 2, np.int32))  # LINEAR (sampled every frame)
                    fc.update()
            if locs is not None:
                rinv = rest[bn].inverted()
                lr = np.array([(rinv @ __import__("mathutils").Vector(l)) for l in locs])
                for i in range(3):
                    fc = cb.fcurves.ensure(dp + ".location", index=i, group_name=bn)
                    fc.keyframe_points.add(n)
                    fc.keyframe_points.foreach_set("co", np.stack([frames, lr[:, i].astype(np.float32)], 1).ravel())
                    fc.keyframe_points.foreach_set("interpolation", np.full(n, 2, np.int32))
                    fc.update()
            if scales is not None:
                for i in range(3):
                    fc = cb.fcurves.ensure(dp + ".scale", index=i, group_name=bn)
                    fc.keyframe_points.add(n)
                    fc.keyframe_points.foreach_set("co", np.stack([frames, scales[:, i].astype(np.float32)], 1).ravel())
                    fc.keyframe_points.foreach_set("interpolation", np.full(n, 2, np.int32))
                    fc.update()
        act.frame_range = (0, clip.length)
        meta[clip.name] = {"frames": clip.length, "seconds": round(clip.length / FPS, 4), "loop": clip.loop,
                           "events": [dict(e, t=round(e["f"] / FPS, 4)) for e in clip.events]}
        # keep each action reachable for the glTF ACTIONS exporter: push to an NLA track
        track = rig.animation_data.nla_tracks.new()
        track.name = clip.name
        strip = track.strips.new(clip.name, 0, act)
        strip.action_slot = slot
        track.mute = True
        rig.animation_data.action = None
    # loop verification with the blender-animation skill's loop_check
    sys.path.insert(0, os.path.join(ROOT, ".claude", "skills", "blender-animation", "scripts"))
    try:
        import loop_check
        checks = {}
        for c in clips:
            if c.loop:
                r = loop_check.run(object=rig.name, action=c.name, frames=[0, c.length], tol_deg=1.0, tol_m=0.002)
                checks[c.name] = {k: r.get(k) for k in ("ok", "loops", "max_pop_deg", "max_pop_m") if k in r}
        meta["_loop_check"] = checks
    except Exception as e:  # noqa: BLE001
        meta["_loop_check"] = {"error": str(e)}
    rig.animation_data.action = None
    # metadata for the game (event timings drive hit frames, footsteps, VFX)
    out_dir = os.path.join(ROOT, "game", "assets", "models", "characters")
    os.makedirs(out_dir, exist_ok=True)
    key = spec["key"]
    with open(os.path.join(out_dir, f"{key}.clips.json"), "w") as f:
        json.dump({k: v for k, v in meta.items() if not k.startswith("_")}, f, indent=1)
    return {"count": len(clips), "loop_check": meta["_loop_check"]}
