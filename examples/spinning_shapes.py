"""A few lit shapes spinning under a sky. Fly around with WASD + mouse, Escape lets go of the mouse.

Run from this folder after `maturin develop --release`:
    python examples/spinning_shapes.py
"""
import math
import wrath

#hi

engine = wrath.Engine("Wrath from Python", 1280, 720, ambient_color=(0.15, 0.15, 0.2, 1.0))
engine.render.hdr = True
engine.render.gamma_correction = True
engine.render.bloom = True
engine.render.shadows = True
engine.set_sky()

engine.camera.position = (0, 1.5, 6)
engine.camera.look_at((0, 0, 0))

floor = engine.add_object("plane", color=(0.6, 0.6, 0.6, 1), position=(0, -1, 0))
floor.scale = (20, 1, 20)

shapes = []
for i, (shape, preset) in enumerate([("cube", "gold"), ("sphere", "chrome"), ("pyramid", "ruby"), ("mobius", "jade")]):
    obj = engine.add_object(shape, position=(i * 2 - 3, 0, 0))
    obj.set_pbr(metallic=0.8, roughness=0.3)
    obj.color = {"gold": (1.0, 0.75, 0.3), "chrome": (0.9, 0.9, 0.9), "ruby": (0.8, 0.1, 0.1), "jade": (0.3, 0.8, 0.5)}[preset]
    shapes.append(obj)

sun = engine.add_light("directional", color=(3, 2.8, 2.5), direction=(-0.4, -1, -0.3))
sun.light_shadows = True

lamp = engine.add_light("point", color=(4, 1, 0.5))
lamp.light_range = 8

font = engine.load_font("/System/Library/Fonts/Supplemental/Arial.ttf", 64)
label = engine.add_text("Space: pause", font, screen=True)
label.size = 0.07
label.position = (0, -0.9, 0)
label.align = "center"

paused = False


def update(dt):
    global paused
    if engine.key_pressed("escape") and not engine.mouse_locked:
        engine.quit()
    if engine.key_pressed("space"):
        paused = not paused
        label.content = "Space: resume" if paused else "Space: pause"
    engine.fly_camera(dt)
    if paused:
        return
    for i, obj in enumerate(shapes):
        obj.rotate((0, 1, 0), 45 * dt * (i + 1))
    t = engine.time
    lamp.position = (math.cos(t) * 3, 1.5, math.sin(t) * 3)


engine.run(update)
