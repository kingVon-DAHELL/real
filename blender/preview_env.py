"""Contact sheet of environment assets (Cycles CPU). Usage: python blender/preview_env.py out.png name1 name2 ..."""
import math, os, sys
import bpy
from mathutils import Vector
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(HERE)
out, names = sys.argv[1], sys.argv[2:]
from PIL import Image, ImageDraw
tiles = []; size = 360
for n in names:
    bpy.ops.wm.open_mainfile(filepath=os.path.join(ROOT, "blender", "sources", "env", f"{n}.blend"))
    sc = bpy.context.scene
    obs = [o for o in sc.objects if o.type == "MESH" and not o.name.endswith("LOD1")]
    for o in sc.objects:
        if o.name.endswith("LOD1"): o.hide_render = True
    sc.render.engine = "CYCLES"; sc.cycles.samples = 12; sc.cycles.use_denoising = True
    sc.render.resolution_x = size; sc.render.resolution_y = size
    w = bpy.data.worlds.new("W"); sc.world = w
    bg = next(nd for nd in w.node_tree.nodes if nd.type == "BACKGROUND"); bg.inputs["Color"].default_value = (0.6, 0.72, 0.9, 1)
    ld = bpy.data.lights.new("Sun", "SUN"); ld.energy = 4; lo = bpy.data.objects.new("Sun", ld); sc.collection.objects.link(lo)
    lo.rotation_euler = (math.radians(50), 0, math.radians(-40))
    cam = bpy.data.objects.new("Cam", bpy.data.cameras.new("Cam")); sc.collection.objects.link(cam); sc.camera = cam
    pts = [o.matrix_world @ Vector(c) for o in obs for c in o.bound_box]
    lo_ = Vector((min(p.x for p in pts), min(p.y for p in pts), min(p.z for p in pts)))
    hi_ = Vector((max(p.x for p in pts), max(p.y for p in pts), max(p.z for p in pts)))
    ctr = (lo_ + hi_) / 2; rad = (hi_ - lo_).length / 2
    cam.data.lens = 35
    cam.location = ctr + Vector((rad * 1.2, -rad * 1.9, rad * 0.8))
    cam.rotation_euler = (ctr - cam.location).to_track_quat("-Z", "Y").to_euler()
    p = out + "_t.png"; sc.render.filepath = p; bpy.ops.render.render(write_still=True)
    im = Image.open(p).convert("RGB"); ImageDraw.Draw(im).text((6, 6), n, fill=(0, 0, 0)); tiles.append(im); os.remove(p)
cols = min(5, len(tiles)); rows = (len(tiles) + cols - 1) // cols
sheet = Image.new("RGB", (size * cols, size * rows))
for i, t in enumerate(tiles): sheet.paste(t, ((i % cols) * size, (i // cols) * size))
sheet.save(out); print("sheet", out)
