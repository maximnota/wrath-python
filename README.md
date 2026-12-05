# wrath (Python)

Python bindings for the [Wrath game engine](https://github.com/maximnota/wrath-game-engine), built with [PyO3](https://pyo3.rs) and [maturin](https://www.maturin.rs).

```python
import wrath

engine = wrath.Engine("Hello", 1280, 720)
cube = engine.add_object("cube")
engine.run(lambda dt: cube.rotate((0, 1, 0), 90 * dt))
```

## Building

The engine comes straight from its GitHub repo (`Cargo.lock` pins the commit; `cargo update -p wrath-game-engine` moves to the latest). Like the engine, the build needs CMake (SDL2 is compiled in statically).

```bash
uv venv && source .venv/bin/activate
```

```bash
uv pip install maturin && maturin develop --release
```

```bash
python examples/spinning_shapes.py
```

`maturin build --release` makes a wheel in `target/wheels/` to install elsewhere. It's built for the stable ABI, so one wheel works on Python 3.9 and newer.

## API

Everything takes and returns plain tuples: `(x, y, z)` for vectors, `(r, g, b, a)` for colours, `(x, y, z, w)` for quaternions. Names are strings and don't care about case, spaces or underscores.

**`Engine(title, width, height, ambient_color=(0.2, 0.2, 0.2, 1))`**

| | |
|---|---|
| `run(update)` | calls `update(dt)` every frame until the window closes or `quit()`; an exception in `update` stops the loop and is raised from `run` |
| `quit()`, `time`, `aspect` | |
| `show_fps`, `show_splash`, `ambient_color`, `fog_color`, `fog_density`, `set_background_color(rgb)`, `save_screenshot(path)` | |
| `camera` | `position`, `front`, `yaw`, `pitch`, `fov`, `speed`, `sensitivity`, `orthographic`, `look_at(target)` |
| `render` | the renderer's switches: `hdr`, `bloom`, `ssao`, `shadows`, `deferred`, `exposure`, `tone_mapping` ("reinhard", "exposure", "aces")… every field of the engine's `RenderSettings` |
| `key_held(name)`, `key_pressed(name)` | `"a"`, `"7"`, `"space"`, `"escape"`, `"left_shift"`, `"up"`, `"f5"`… |
| `mouse_delta`, `mouse_clicked`, `mouse_locked`, `fly_camera(dt)` | |
| `add_object(shape, texture=None, color=None, position=None)` | `shape` is `"cube"`, `"sphere"`, `"plane"`, `"pyramid"`, `"circle"`, `"triangle"`, `"quad"`, `"mobius"` or the path of an `.obj` |
| `add_mesh(vertices, indices, texture=None, color=None)` | vertices are `((x, y, z), (nx, ny, nz), (u, v))` |
| `add_light(kind="point", color=(1, 1, 1), direction=None, inner_angle=12.5, outer_angle=17.5)` | `"point"`, `"directional"` or `"spot"` |
| `load_texture(path)`, `add_texture_rgba(w, h, bytes, pixel_art=False)`, `white_texture` | |
| `load_font(path, size)`, `add_text(content, font, screen=False)` | |
| `load_sound(path)`, `play_sound(sound)`, `play_music(sound, volume_db=0)` | |
| `set_sky(...)`, `load_environment_hdr(path)`, `clear_environment()` | |

**`Object`**: `position`, `rotation`, `scale` (a tuple or one number), `set_euler(degrees)`, `rotate(axis, degrees)`, `color`, `texture`, `visible`, `cast_shadows`, `light`, `light_range`, `light_shadows`, `light_direction`, and material: `shading`, `set_pbr(metallic, roughness)`, `set_material_preset("gold")`, `metallic`, `roughness`, `ao`, `shininess`, `specular`, `emission_strength`, `normal_map`, `specular_map`, `emission_map`.

**`Text`**: `content`, `align`, `position`, `size`, `color`, `visible`, `screen`.

Not bound yet: particles, custom shaders, and embedding sounds/textures from bytes at compile time (load them from files instead).

## How `run` works

The engine's `run` takes a Rust closure and holds the engine mutably for the whole loop. The bindings pass Python the `&mut Engine` each frame's closure receives, so the `Engine` object and every handle keep working inside `update`. Calling `run` again from inside `update` raises an error.
