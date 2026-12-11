"""Signed-distance-field modelling kit for organic, animated-film style characters.

Characters are described as a list of primitives (spheres, ellipsoids, tapered capsules, boxes),
each tagged with the bone that owns it. The field is a *smooth union* (polynomial smooth-min) so
limbs flow into the torso like a sculpt, and the per-primitive blend factors double as skin weights:
a vertex near the elbow is influenced by both the upper-arm and forearm primitives, giving the
50/50 joint blend recommended by the blender-character-rigging skill without manual painting.

Pure numpy + scikit-image (marching cubes). No bpy import here, so it is unit-testable.
"""
from __future__ import annotations

import numpy as np
from skimage import measure


def _q_from_axis(a: np.ndarray, b: np.ndarray) -> np.ndarray:
    """3x3 rotation that maps unit vector a onto b."""
    a = a / np.linalg.norm(a)
    b = b / np.linalg.norm(b)
    v = np.cross(a, b)
    c = float(np.dot(a, b))
    if c < -0.999999:
        # opposite: rotate 180 around any perpendicular axis
        p = np.array([1.0, 0, 0]) if abs(a[0]) < 0.9 else np.array([0, 1.0, 0])
        v = np.cross(a, p)
        v /= np.linalg.norm(v)
        return 2 * np.outer(v, v) - np.eye(3)
    vx = np.array([[0, -v[2], v[1]], [v[2], 0, -v[0]], [-v[1], v[0], 0]])
    return np.eye(3) + vx + vx @ vx * (1.0 / (1.0 + c))


def euler_matrix(rx=0.0, ry=0.0, rz=0.0) -> np.ndarray:
    """XYZ euler (degrees) -> 3x3 matrix (applied X then Y then Z)."""
    rx, ry, rz = np.radians([rx, ry, rz])
    cx, sx, cy, sy, cz, sz = np.cos(rx), np.sin(rx), np.cos(ry), np.sin(ry), np.cos(rz), np.sin(rz)
    X = np.array([[1, 0, 0], [0, cx, -sx], [0, sx, cx]])
    Y = np.array([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]])
    Z = np.array([[cz, -sz, 0], [sz, cz, 0], [0, 0, 1]])
    return Z @ Y @ X


class Prim:
    """One SDF primitive. `bone` owns it for skinning; `blend` is its smooth-union radius (m)."""

    def __init__(self, kind, bone, blend=0.04, negative=False, rigid=False, **p):
        self.kind = kind
        self.bone = bone
        self.blend = blend
        self.negative = negative
        self.rigid = rigid  # rigid parts keep 100% weight on their bone (props, armour plates)
        self.p = p

    # ---------------------------------------------------------------- distance
    def dist(self, P: np.ndarray) -> np.ndarray:
        k = self.kind
        p = self.p
        if k == "sphere":
            return np.linalg.norm(P - p["c"], axis=-1) - p["r"]
        if k == "ellipsoid":
            R = p.get("rot", np.eye(3))
            q = (P - p["c"]) @ R  # into local frame
            r = np.asarray(p["r"], dtype=float)
            # Inigo Quilez's bound-correct ellipsoid approximation
            k0 = np.linalg.norm(q / r, axis=-1)
            k1 = np.linalg.norm(q / (r * r), axis=-1)
            outside = k0 * (k0 - 1.0) / np.maximum(k1, 1e-9)
            # the IQ bound degenerates to 0 at the centre; use a scaled radial estimate inside
            inside = (k0 - 1.0) * float(np.min(r))
            return np.where(k0 < 1.0, inside, outside)
        if k == "capsule":  # tapered capsule (round cone) from a (radius ra) to b (radius rb)
            a, b, ra, rb = p["a"], p["b"], p["ra"], p["rb"]
            ba = b - a
            l2 = float(np.dot(ba, ba))
            pa = P - a
            h = np.clip((pa @ ba) / l2, 0.0, 1.0)
            r = ra + (rb - ra) * h
            return np.linalg.norm(pa - h[..., None] * ba, axis=-1) - r
        if k == "box":  # rounded box
            R = p.get("rot", np.eye(3))
            q = np.abs((P - p["c"]) @ R) - (np.asarray(p["h"]) - p.get("round", 0.0))
            outside = np.linalg.norm(np.maximum(q, 0.0), axis=-1)
            inside = np.minimum(np.max(q, axis=-1), 0.0)
            return outside + inside - p.get("round", 0.0)
        if k == "torus":  # horizontal ring around local Z (Blender up) axis
            R = p.get("rot", np.eye(3))
            q = (P - p["c"]) @ R
            xy = np.sqrt(q[..., 0] ** 2 + q[..., 1] ** 2) - p["R"]
            return np.sqrt(xy ** 2 + (q[..., 2] / p.get("squash", 1.0)) ** 2) - p["r"]
        if k == "cone":  # capped cone from a (ra) to b (rb) with sharp-ish tip: reuse capsule w/ tiny rb
            return Prim("capsule", self.bone, a=p["a"], b=p["b"], ra=p["ra"], rb=p["rb"]).dist(P)
        raise ValueError(k)

    def bounds(self):
        p = self.p
        if self.kind == "sphere":
            r = p["r"]
            return p["c"] - r, p["c"] + r
        if self.kind == "ellipsoid":
            r = float(np.max(p["r"]))
            return p["c"] - r, p["c"] + r
        if self.kind in ("capsule", "cone"):
            r = max(p["ra"], p["rb"])
            lo = np.minimum(p["a"], p["b"]) - r
            hi = np.maximum(p["a"], p["b"]) + r
            return lo, hi
        if self.kind == "box":
            r = float(np.linalg.norm(p["h"]))
            return p["c"] - r, p["c"] + r
        if self.kind == "torus":
            r = p["R"] + p["r"] * max(1.0, p.get("squash", 1.0))
            return p["c"] - r, p["c"] + r
        raise ValueError(self.kind)


# ----------------------------------------------------------------------- helpers to build prims
def sphere(bone, c, r, **kw):
    return Prim("sphere", bone, c=np.asarray(c, float), r=float(r), **kw)


def ellipsoid(bone, c, r, rot=(0, 0, 0), **kw):
    return Prim("ellipsoid", bone, c=np.asarray(c, float), r=np.asarray(r, float), rot=euler_matrix(*rot), **kw)


def capsule(bone, a, b, ra, rb=None, **kw):
    return Prim("capsule", bone, a=np.asarray(a, float), b=np.asarray(b, float), ra=float(ra),
                rb=float(ra if rb is None else rb), **kw)


def box(bone, c, h, rot=(0, 0, 0), round=0.01, **kw):
    return Prim("box", bone, c=np.asarray(c, float), h=np.asarray(h, float), rot=euler_matrix(*rot), round=round, **kw)


def torus(bone, c, R, r, rot=(0, 0, 0), squash=1.0, **kw):
    return Prim("torus", bone, c=np.asarray(c, float), R=float(R), r=float(r), rot=euler_matrix(*rot), squash=squash, **kw)


# ----------------------------------------------------------------------- field evaluation
def evaluate(prims, P):
    """Smooth union of all prims at points P (N,3). Returns (distance, per-prim influence (N,M))."""
    n = P.shape[0]
    d = np.full(n, 1e3)
    infl = np.zeros((n, len(prims)), dtype=np.float32)
    for i, pr in enumerate(prims):
        di = pr.dist(P)
        k = pr.blend
        if pr.negative:
            # smooth subtraction: max(d, -di) blended
            h = np.clip(0.5 - 0.5 * (d + di) / k, 0.0, 1.0)
            d = d * (1 - h) + (-di) * h + k * h * (1 - h)
            continue
        h = np.clip(0.5 + 0.5 * (di - d) / k, 0.0, 1.0)  # h=1 -> keep d, h=0 -> take di
        d = d * h + di * (1 - h) - k * h * (1 - h)
        # membership: how close this prim is to the surface relative to its blend radius
    for i, pr in enumerate(prims):
        if pr.negative:
            continue
        di = pr.dist(P)
        reach = max(pr.blend, 0.015) * 1.6
        infl[:, i] = np.clip(1.0 - np.maximum(di - d, 0.0) / reach, 0.0, 1.0) ** 2
    return d, infl


def polygonize(prims, voxel=0.012, pad=0.06):
    """Marching cubes over the bounding box of all positive prims. Returns verts (N,3), faces (F,3)."""
    los, his = zip(*[p.bounds() for p in prims if not p.negative])
    lo = np.min(los, axis=0) - pad
    hi = np.max(his, axis=0) + pad
    shape = np.ceil((hi - lo) / voxel).astype(int) + 1
    xs = [lo[i] + np.arange(shape[i]) * voxel for i in range(3)]
    grid = np.stack(np.meshgrid(*xs, indexing="ij"), axis=-1).reshape(-1, 3)
    vals = np.empty(grid.shape[0], dtype=np.float32)
    chunk = 400_000
    for s in range(0, grid.shape[0], chunk):
        vals[s:s + chunk] = _dist_only(prims, grid[s:s + chunk])
    vol = vals.reshape(shape)
    verts, faces, _n, _v = measure.marching_cubes(vol, level=0.0, spacing=(voxel, voxel, voxel))
    verts = verts + lo
    # marching_cubes winding is inward for our sign convention -> flip so normals point out
    faces = faces[:, ::-1].copy()
    return verts.astype(np.float64), faces.astype(np.int64)


def _dist_only(prims, P):
    d = np.full(P.shape[0], 1e3)
    for pr in prims:
        di = pr.dist(P)
        k = pr.blend
        if pr.negative:
            h = np.clip(0.5 - 0.5 * (d + di) / k, 0.0, 1.0)
            d = d * (1 - h) + (-di) * h + k * h * (1 - h)
        else:
            h = np.clip(0.5 + 0.5 * (di - d) / k, 0.0, 1.0)
            d = d * h + di * (1 - h) - k * h * (1 - h)
    return d


def skin_weights(prims, verts, bones, limit=4, rigid_snap=0.004):
    """Per-vertex bone weights from primitive membership. Returns (N, len(bones)) normalised, <=limit."""
    d, infl = evaluate(prims, verts)
    W = np.zeros((verts.shape[0], len(bones)), dtype=np.float64)
    bidx = {b: i for i, b in enumerate(bones)}
    rigid_mask = np.zeros(verts.shape[0], bool)
    for i, pr in enumerate(prims):
        if pr.negative or pr.bone is None:
            continue
        if pr.rigid:
            near = pr.dist(verts) < rigid_snap
            W[near] = 0.0
            W[near, bidx[pr.bone]] = 1.0
            rigid_mask |= near
            continue
        w = infl[:, i].astype(np.float64)
        w[rigid_mask] = 0.0
        W[:, bidx[pr.bone]] += w
    # fallback: anything unweighted goes to the closest prim's bone
    empty = W.sum(1) < 1e-6
    if empty.any():
        best = np.full(empty.sum(), 1e9)
        arg = np.zeros(empty.sum(), int)
        for i, pr in enumerate(prims):
            if pr.negative or pr.bone is None:
                continue
            di = pr.dist(verts[empty])
            m = di < best
            best[m] = di[m]
            arg[m] = bidx[pr.bone]
        W[np.where(empty)[0], arg] = 1.0
    # limit influences
    if limit:
        idx = np.argsort(-W, axis=1)[:, limit:]
        np.put_along_axis(W, idx, 0.0, axis=1)
    W[W < 0.01] = 0.0
    W /= np.maximum(W.sum(1, keepdims=True), 1e-9)
    return W


# ----------------------------------------------------------------------- colour painting
class Paint:
    """A colour region: a primitive (distance <= 0 means inside) with a soft edge."""

    def __init__(self, prim, color, soft=0.01, where=None):
        self.prim = prim
        self.color = np.asarray(color, float)
        self.soft = soft
        self.where = where  # optional callable(verts)->mask factor 0..1


def srgb(hexstr):
    h = hexstr.lstrip("#")
    c = np.array([int(h[i:i + 2], 16) / 255.0 for i in (0, 2, 4)])
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)  # -> linear


def smooth_colors(col, faces, iters=3, amount=0.5):
    """Laplacian smoothing of per-vertex colours over mesh adjacency (removes jagged region edges)."""
    from scipy import sparse
    n = col.shape[0]
    i = np.concatenate([faces[:, 0], faces[:, 1], faces[:, 2], faces[:, 1], faces[:, 2], faces[:, 0]])
    j = np.concatenate([faces[:, 1], faces[:, 2], faces[:, 0], faces[:, 0], faces[:, 1], faces[:, 2]])
    A = sparse.csr_matrix((np.ones(i.size), (i, j)), shape=(n, n))
    A.data[:] = 1.0
    deg = np.asarray(A.sum(1)).ravel()
    deg[deg == 0] = 1
    for _ in range(iters):
        col = col * (1 - amount) + (A @ col) / deg[:, None] * amount
    return col


def paint(verts, base, layers, noise=0.035, seed=1):
    """Layered colour: later layers paint over earlier. Adds subtle fur-like value noise."""
    col = np.tile(np.asarray(base, float), (verts.shape[0], 1))
    for L in layers:
        dist = L.prim.dist(verts)
        f = np.clip(0.5 - dist / max(L.soft, 1e-4) * 0.5, 0.0, 1.0)
        f = f * f * (3 - 2 * f)
        if L.where is not None:
            f = f * L.where(verts)
        col = col * (1 - f[:, None]) + L.color[None, :] * f[:, None]
    if noise:
        rng = np.random.default_rng(seed)
        # low-frequency + high-frequency variation (reads as fur clumps under lighting)
        hf = rng.normal(0, noise, verts.shape[0])
        lf = (np.sin(verts[:, 0] * 37.0) * np.sin(verts[:, 1] * 41.0 + 1.3) * np.sin(verts[:, 2] * 29.0 + 0.7)) * noise
        col = col * (1.0 + hf[:, None] + lf[:, None])
    return np.clip(col, 0.0, 1.0)
