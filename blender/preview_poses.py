"""Render a contact sheet of animation poses from a built character .blend (Cycles CPU, headless).
Usage: python blender/preview_poses.py bao out.png attack1:6 run:5 guard:0 ...
"""
import math, os, sys
import bpy
from mathutils import Vector
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(HERE)
name, out, specs = sys.argv[1], sys.argv[2], sys.argv[3:]
bpy.ops.wm.open_mainfile(filepath=os.path.join(ROOT, "blender", "sources", "characters", f"{name}.blend"))
sc = bpy.context.scene
rig = next(o for o in sc.objects if o.type == "ARMATURE")
meshes = [o for o in sc.objects if o.type == "MESH" and not o.name.endswith("LOD1")]
for o in sc.objects:
    if o.name.endswith("LOD1"):
        o.hide_render = True
sc.render.engine = "CYCLES"; sc.cycles.samples = 10; sc.cycles.use_denoising = True
size = 300; sc.render.resolution_x = size; sc.render.resolution_y = size
w = bpy.data.worlds.new("W"); sc.world = w
bg = next(n for n in w.node_tree.nodes if n.type == "BACKGROUND"); bg.inputs["Color"].default_value = (0.55, 0.65, 0.8, 1)
for nm, rot, en in (("Key", (50, 0, -35), 4.0), ("Rim", (60, 0, 150), 3.0)):
    ld = bpy.data.lights.new(nm, "SUN"); ld.energy = en
    lo = bpy.data.objects.new(nm, ld); sc.collection.objects.link(lo); lo.rotation_euler = [math.radians(a) for a in rot]
cam = bpy.data.objects.new("Cam", bpy.data.cameras.new("Cam")); sc.collection.objects.link(cam); sc.camera = cam
cam.data.lens = 50
h = max((o.matrix_world @ Vector(c)).z for o in meshes for c in o.bound_box)
from PIL import Image, ImageDraw
tiles = []
for s in specs:
    clip, fr = s.split(":"); fr = int(fr); yaw = 35
    if "@" in clip:
        clip, yaw = clip.split("@"); yaw = float(yaw)
    rig.animation_data.action = bpy.data.actions[clip]
    rig.animation_data.action_slot = rig.animation_data.action.slots[0]
    sc.frame_set(fr)
    r = h * 2.6; a = math.radians(yaw)
    cam.location = (r * math.sin(a), -r * math.cos(a), h * 0.55)
    cam.rotation_euler = (Vector((0, 0, h * 0.45)) - cam.location).to_track_quat("-Z", "Y").to_euler()
    p = out + f"_{len(tiles)}.png"; sc.render.filepath = p
    bpy.ops.render.render(write_still=True)
    im = Image.open(p).convert("RGB"); ImageDraw.Draw(im).text((6, 6), s, fill=(0, 0, 0)); tiles.append(im); os.remove(p)
cols = min(6, len(tiles)); rows = (len(tiles) + cols - 1) // cols
sheet = Image.new("RGB", (size * cols, size * rows), (90, 90, 90))
for i, t in enumerate(tiles):
    sheet.paste(t, ((i % cols) * size, (i // cols) * size))
sheet.save(out)
print("sheet", out)
