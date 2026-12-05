//! Python bindings for the Wrath game engine.
//!
//! ```python
//! import wrath
//! engine = wrath.Engine("Hello", 1280, 720)
//! cube = engine.add_object("cube")
//! engine.run(lambda dt: cube.rotate((0, 1, 0), 90 * dt))
//! ```
//!
//! Handles (`Object`, `Text`, `Camera`...) keep a reference to their `Engine`, so their
//! properties read and write straight into it.

mod names;

use std::ptr::NonNull;

use glam::{EulerRot, Quat, Vec3, Vec4};
use pyo3::exceptions::{PyAttributeError, PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use wrath_game_engine as w;

type V2 = (f32, f32);
type V3 = (f32, f32, f32);
type V4 = (f32, f32, f32, f32);

fn runtime(e: String) -> PyErr {
    PyRuntimeError::new_err(e)
}

fn value(e: String) -> PyErr {
    PyValueError::new_err(e)
}

// ---------------------------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------------------------

/// The window, the scene and the game loop.
///
/// `run(update)` calls `update(dt)` every frame. While it runs, the engine is reached through
/// `frame` (the `&mut Engine` that `run` hands its closure) instead of `owned`, so Python can
/// keep using this object and its handles inside the callback.
#[pyclass(unsendable, module = "wrath")]
struct Engine {
    owned: NonNull<w::Engine>,
    frame: *mut w::Engine,
    in_run: bool,
}

impl Drop for Engine {
    fn drop(&mut self) {
        // Safety: `owned` came from Box::into_raw in `new` and is freed only here.
        drop(unsafe { Box::from_raw(self.owned.as_ptr()) });
    }
}

impl Engine {
    fn e(&mut self) -> &mut w::Engine {
        // Safety: outside `run` nothing else touches `owned`; inside it `frame` is the reference
        // `run` gave this frame's callback, which Rust isn't using while Python runs.
        unsafe {
            if self.frame.is_null() { self.owned.as_mut() } else { &mut *self.frame }
        }
    }
}

/// Runs `f` with the engine behind a Python `Engine` object.
fn with_engine<R>(engine: &Py<Engine>, py: Python<'_>, f: impl FnOnce(&mut w::Engine) -> R) -> R {
    let mut engine = engine.bind(py).borrow_mut();
    f(engine.e())
}

#[pymethods]
impl Engine {
    #[new]
    #[pyo3(signature = (title = "Wrath", width = 1280, height = 720, ambient_color = (0.2, 0.2, 0.2, 1.0)))]
    fn new(title: &str, width: i32, height: i32, ambient_color: V4) -> PyResult<Self> {
        let engine = w::Engine::new(title, width, height, ambient_color.into()).map_err(runtime)?;
        Ok(Self {
            owned: NonNull::from(Box::leak(Box::new(engine))),
            frame: std::ptr::null_mut(),
            in_run: false,
        })
    }

    /// Calls `update(dt)` every frame until the window closes or `quit()` is called.
    /// An exception raised by `update` stops the loop and is raised again here.
    fn run(slf: &Bound<'_, Self>, update: Py<PyAny>) -> PyResult<()> {
        let py = slf.py();
        let owned = {
            let mut me = slf.borrow_mut();
            if me.in_run {
                return Err(runtime("Engine.run is already running".into()));
            }
            me.in_run = true;
            me.owned
        };

        let mut error = None;
        // Safety: see `Engine::e`. `in_run` stops a second run on the same engine.
        unsafe {
            (*owned.as_ptr()).run(|engine, dt| {
                slf.borrow_mut().frame = engine;
                let result = py.check_signals().and_then(|()| update.call1(py, (dt,)).map(drop));
                slf.borrow_mut().frame = std::ptr::null_mut();
                if let Err(e) = result {
                    error = Some(e);
                    engine.quit();
                }
            });
        }

        slf.borrow_mut().in_run = false;
        error.map_or(Ok(()), Err)
    }

    fn quit(&mut self) {
        self.e().quit();
    }

    /// Seconds since the engine started.
    #[getter]
    fn time(&mut self) -> f32 {
        self.e().time()
    }

    /// Window width / height.
    #[getter]
    fn aspect(&mut self) -> f32 {
        self.e().aspect()
    }

    #[getter]
    fn show_fps(&mut self) -> bool {
        self.e().show_fps
    }
    #[setter]
    fn set_show_fps(&mut self, show: bool) {
        self.e().show_fps = show;
    }

    #[getter]
    fn show_splash(&mut self) -> bool {
        self.e().show_splash
    }
    #[setter]
    fn set_show_splash(&mut self, show: bool) {
        self.e().show_splash = show;
    }

    #[getter]
    fn ambient_color(&mut self) -> V4 {
        self.e().ambient_color.into()
    }
    #[setter]
    fn set_ambient_color(&mut self, color: V4) {
        self.e().ambient_color = color.into();
    }

    #[getter]
    fn fog_color(&mut self) -> V3 {
        self.e().fog_color.into()
    }
    #[setter]
    fn set_fog_color(&mut self, color: V3) {
        self.e().fog_color = color.into();
    }

    #[getter]
    fn fog_density(&mut self) -> f32 {
        self.e().fog_density
    }
    #[setter]
    fn set_fog_density(&mut self, density: f32) {
        self.e().fog_density = density;
    }

    fn set_background_color(&mut self, color: V3) {
        self.e().set_background_color(color.0, color.1, color.2);
    }

    /// Saves the next frame to a PNG.
    fn save_screenshot(&mut self, path: &str) {
        self.e().save_screenshot(path);
    }

    #[getter]
    fn camera(slf: Py<Self>) -> Camera {
        Camera { engine: slf }
    }

    #[getter]
    fn render(slf: Py<Self>) -> RenderSettings {
        RenderSettings { engine: slf }
    }

    // --- input ---

    /// True while the key is down, e.g. `key_held("w")`, `key_held("left_shift")`.
    fn key_held(&mut self, key: &str) -> PyResult<bool> {
        let key = names::key(key).map_err(value)?;
        Ok(self.e().key_held(key))
    }

    /// True only on the frame the key went down.
    fn key_pressed(&mut self, key: &str) -> PyResult<bool> {
        let key = names::key(key).map_err(value)?;
        Ok(self.e().key_pressed(key))
    }

    /// How far the mouse moved since last frame, in pixels.
    #[getter]
    fn mouse_delta(&mut self) -> V2 {
        self.e().mouse_delta().into()
    }

    #[getter]
    fn mouse_clicked(&mut self) -> bool {
        self.e().mouse_clicked()
    }

    #[getter]
    fn mouse_locked(&mut self) -> bool {
        self.e().mouse_locked()
    }
    #[setter]
    fn set_mouse_locked(&mut self, locked: bool) {
        self.e().set_mouse_locked(locked);
    }

    /// Click to grab the mouse, look around with it, move with WASD (Escape lets go).
    fn fly_camera(&mut self, dt: f32) {
        self.e().fly_camera(dt);
    }

    // --- textures ---

    /// The plain white texture objects use when they have none.
    #[getter]
    fn white_texture(&mut self) -> Texture {
        Texture { id: self.e().white_texture() }
    }

    fn load_texture(&mut self, path: &str) -> PyResult<Texture> {
        Ok(Texture { id: self.e().load_texture(path).map_err(runtime)? })
    }

    /// A texture from raw RGBA bytes (width * height * 4 of them).
    #[pyo3(signature = (width, height, pixels, pixel_art = false))]
    fn add_texture_rgba(&mut self, width: u32, height: u32, pixels: &[u8], pixel_art: bool) -> PyResult<Texture> {
        if pixels.len() != (width * height * 4) as usize {
            return Err(value(format!("Expected {} bytes of RGBA, got {}", width * height * 4, pixels.len())));
        }
        Ok(Texture { id: self.e().add_texture_rgba(width, height, pixels, pixel_art).map_err(runtime)? })
    }

    // --- objects ---

    /// Adds a shape: a primitive name ("cube", "sphere", "plane", "pyramid", "circle",
    /// "triangle", "quad", "mobius") or the path of an .obj model.
    #[pyo3(signature = (shape, texture = None, color = None, position = None))]
    fn add_object(slf: &Bound<'_, Self>, shape: &str, texture: Option<Texture>, color: Option<V4>, position: Option<V3>) -> PyResult<Object> {
        let mut me = slf.borrow_mut();
        let engine = me.e();
        let texture = texture.map_or(engine.white_texture(), |t| t.id);
        let color = color.map(Vec4::from);
        let id = match names::primitive(shape) {
            Some(primitive) => engine.add_object(primitive, texture, color),
            None => engine.add_object(shape, texture, color),
        }
        .map_err(runtime)?;
        if let Some(position) = position {
            engine.object(id).transform.position = position.into();
        }
        Ok(Object { engine: slf.clone().unbind(), id })
    }

    /// Adds a shape from your own vertices: a list of ((x, y, z), (nx, ny, nz), (u, v)) and
    /// a list of indices, three per triangle.
    #[pyo3(signature = (vertices, indices, texture = None, color = None))]
    fn add_mesh(slf: &Bound<'_, Self>, vertices: Vec<(V3, V3, V2)>, indices: Vec<u32>, texture: Option<Texture>, color: Option<V4>) -> PyResult<Object> {
        if let Some(bad) = indices.iter().find(|&&i| i as usize >= vertices.len()) {
            return Err(value(format!("Index {bad} is past the {} vertices", vertices.len())));
        }
        let vertices = vertices
            .into_iter()
            .map(|(p, n, uv)| w::Vertex::new([p.0, p.1, p.2], [n.0, n.1, n.2], [uv.0, uv.1]))
            .collect();
        let mut me = slf.borrow_mut();
        let engine = me.e();
        let texture = texture.map_or(engine.white_texture(), |t| t.id);
        let id = engine.add_object((vertices, indices), texture, color.map(Vec4::from)).map_err(runtime)?;
        Ok(Object { engine: slf.clone().unbind(), id })
    }

    /// Adds a light. `kind` is "point", "directional" (needs `direction`) or "spot"
    /// (needs `direction`, and takes `inner_angle`/`outer_angle` in degrees).
    #[pyo3(signature = (kind = "point", color = (1.0, 1.0, 1.0), direction = None, inner_angle = 12.5, outer_angle = 17.5))]
    fn add_light(slf: &Bound<'_, Self>, kind: &str, color: V3, direction: Option<V3>, inner_angle: f32, outer_angle: f32) -> PyResult<Object> {
        let need_direction = || direction.map(Vec3::from).ok_or_else(|| value(format!("A {kind} light needs a direction")));
        let kind = match kind {
            "point" => w::LightKind::Point,
            "directional" => w::LightKind::Directional { direction: need_direction()? },
            "spot" => w::LightKind::Spot { direction: need_direction()?, inner_angle, outer_angle },
            _ => return Err(value(format!("Unknown light kind {kind:?}, use \"point\", \"directional\" or \"spot\""))),
        };
        let id = slf.borrow_mut().e().add_light(kind, color.into()).map_err(runtime)?;
        Ok(Object { engine: slf.clone().unbind(), id })
    }

    // --- text ---

    fn load_font(&mut self, path: &str, size: f32) -> PyResult<Font> {
        Ok(Font { id: self.e().load_font(path, size).map_err(runtime)? })
    }

    /// Text in the world, or on the screen with `screen=True`.
    #[pyo3(signature = (content, font, screen = false))]
    fn add_text(slf: &Bound<'_, Self>, content: &str, font: Font, screen: bool) -> PyResult<Text> {
        let mut me = slf.borrow_mut();
        let engine = me.e();
        let id = engine.add_text(content, font.id).map_err(runtime)?;
        engine.text(id).screen = screen;
        Ok(Text { engine: slf.clone().unbind(), id })
    }

    // --- sound ---

    fn load_sound(&mut self, path: &str) -> PyResult<Sound> {
        Ok(Sound { id: self.e().load_sound(path).map_err(runtime)? })
    }

    fn play_sound(&mut self, sound: Sound) {
        self.e().play_sound(sound.id);
    }

    /// Loops the sound, `volume_db` is in decibels (0 = as recorded, -6 = about half).
    #[pyo3(signature = (sound, volume_db = 0.0))]
    fn play_music(&mut self, sound: Sound, volume_db: f32) {
        self.e().play_music(sound.id, volume_db);
    }

    // --- environment ---

    /// A procedural sky that also lights PBR materials. Leave out anything to keep its default.
    #[pyo3(signature = (zenith = None, horizon = None, ground = None, sun_direction = None, sun_color = None, sun_size = None))]
    fn set_sky(&mut self, zenith: Option<V3>, horizon: Option<V3>, ground: Option<V3>, sun_direction: Option<V3>, sun_color: Option<V3>, sun_size: Option<f32>) -> PyResult<()> {
        let default = w::Sky::default();
        let sky = w::Sky {
            zenith: zenith.map_or(default.zenith, Vec3::from),
            horizon: horizon.map_or(default.horizon, Vec3::from),
            ground: ground.map_or(default.ground, Vec3::from),
            sun_direction: sun_direction.map_or(default.sun_direction, Vec3::from),
            sun_color: sun_color.map_or(default.sun_color, Vec3::from),
            sun_size: sun_size.unwrap_or(default.sun_size),
        };
        self.e().set_environment_sky(sky).map_err(runtime)
    }

    /// An equirectangular .hdr image as the sky and ambient light.
    fn load_environment_hdr(&mut self, path: &str) -> PyResult<()> {
        self.e().load_environment_hdr(path).map_err(runtime)
    }

    fn clear_environment(&mut self) {
        self.e().clear_environment();
    }
}

// ---------------------------------------------------------------------------------------------
// Plain handles
// ---------------------------------------------------------------------------------------------

#[pyclass(frozen, from_py_object, module = "wrath")]
#[derive(Clone)]
struct Texture {
    id: w::TextureId,
}

#[pymethods]
impl Texture {
    fn __repr__(&self) -> String {
        format!("<wrath.{:?}>", self.id)
    }
    fn __eq__(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

#[pyclass(frozen, from_py_object, module = "wrath")]
#[derive(Clone)]
struct Font {
    id: w::FontId,
}

#[pyclass(frozen, from_py_object, module = "wrath")]
#[derive(Clone)]
struct Sound {
    id: w::SoundId,
}

// ---------------------------------------------------------------------------------------------
// Object
// ---------------------------------------------------------------------------------------------

/// Something in the scene: a shape or a light. Its properties change the engine directly.
#[pyclass(unsendable, module = "wrath")]
struct Object {
    engine: Py<Engine>,
    id: w::ObjectId,
}

impl Object {
    fn with<R>(&self, py: Python<'_>, f: impl FnOnce(&mut w::Object) -> R) -> R {
        with_engine(&self.engine, py, |engine| f(engine.object(self.id)))
    }
}

#[pymethods]
impl Object {
    fn __repr__(&self) -> String {
        format!("<wrath.{:?}>", self.id)
    }

    #[getter]
    fn position(&self, py: Python<'_>) -> V3 {
        self.with(py, |o| o.transform.position.into())
    }
    #[setter]
    fn set_position(&self, py: Python<'_>, position: V3) {
        self.with(py, |o| o.transform.position = position.into());
    }

    /// A quaternion (x, y, z, w).
    #[getter]
    fn rotation(&self, py: Python<'_>) -> V4 {
        self.with(py, |o| o.transform.rotation.into())
    }
    #[setter]
    fn set_rotation(&self, py: Python<'_>, rotation: V4) {
        self.with(py, |o| o.transform.rotation = Quat::from_xyzw(rotation.0, rotation.1, rotation.2, rotation.3).normalize());
    }

    /// Sets the rotation from angles in degrees, applied X then Y then Z.
    fn set_euler(&self, py: Python<'_>, degrees: V3) {
        let (x, y, z) = degrees;
        self.with(py, |o| o.transform.rotation = Quat::from_euler(EulerRot::XYZ, x.to_radians(), y.to_radians(), z.to_radians()));
    }

    /// Turns the object `degrees` further around `axis` (in world space).
    fn rotate(&self, py: Python<'_>, axis: V3, degrees: f32) -> PyResult<()> {
        let axis = Vec3::from(axis).try_normalize().ok_or_else(|| value("The axis can't be (0, 0, 0)".into()))?;
        self.with(py, |o| o.transform.rotation = (Quat::from_axis_angle(axis, degrees.to_radians()) * o.transform.rotation).normalize());
        Ok(())
    }

    /// A tuple (x, y, z), or set it to one number to scale evenly.
    #[getter]
    fn scale(&self, py: Python<'_>) -> V3 {
        self.with(py, |o| o.transform.scale.into())
    }
    #[setter]
    fn set_scale(&self, py: Python<'_>, scale: &Bound<'_, PyAny>) -> PyResult<()> {
        let scale = match scale.extract::<f32>() {
            Ok(s) => Vec3::splat(s),
            Err(_) => Vec3::from(scale.extract::<V3>()?),
        };
        self.with(py, |o| o.transform.scale = scale);
        Ok(())
    }

    /// (r, g, b, a). Values above 1 glow when bloom is on.
    #[getter]
    fn color(&self, py: Python<'_>) -> V4 {
        self.with(py, |o| o.color.into())
    }
    #[setter]
    fn set_color(&self, py: Python<'_>, color: &Bound<'_, PyAny>) -> PyResult<()> {
        let color = match color.extract::<V4>() {
            Ok(c) => Vec4::from(c),
            Err(_) => Vec3::from(color.extract::<V3>()?).extend(1.0),
        };
        self.with(py, |o| o.color = color);
        Ok(())
    }

    #[getter]
    fn texture(&self, py: Python<'_>) -> Texture {
        Texture { id: self.with(py, |o| o.texture) }
    }
    #[setter]
    fn set_texture(&self, py: Python<'_>, texture: Texture) {
        self.with(py, |o| o.texture = texture.id);
    }

    #[getter]
    fn visible(&self, py: Python<'_>) -> bool {
        self.with(py, |o| o.visible)
    }
    #[setter]
    fn set_visible(&self, py: Python<'_>, visible: bool) {
        self.with(py, |o| o.visible = visible);
    }

    #[getter]
    fn cast_shadows(&self, py: Python<'_>) -> bool {
        self.with(py, |o| o.cast_shadows)
    }
    #[setter]
    fn set_cast_shadows(&self, py: Python<'_>, cast: bool) {
        self.with(py, |o| o.cast_shadows = cast);
    }

    /// Whether this object gives off light (its color is the light's color).
    #[getter]
    fn light(&self, py: Python<'_>) -> bool {
        self.with(py, |o| o.light)
    }
    #[setter]
    fn set_light(&self, py: Python<'_>, light: bool) {
        self.with(py, |o| o.light = light);
    }

    #[getter]
    fn light_range(&self, py: Python<'_>) -> f32 {
        self.with(py, |o| o.light_range)
    }
    #[setter]
    fn set_light_range(&self, py: Python<'_>, range: f32) {
        self.with(py, |o| o.light_range = range);
    }

    #[getter]
    fn light_shadows(&self, py: Python<'_>) -> bool {
        self.with(py, |o| o.light_shadows)
    }
    #[setter]
    fn set_light_shadows(&self, py: Python<'_>, shadows: bool) {
        self.with(py, |o| o.light_shadows = shadows);
    }

    /// The direction a directional or spot light shines; None for point lights.
    #[getter]
    fn light_direction(&self, py: Python<'_>) -> Option<V3> {
        self.with(py, |o| match o.light_kind {
            w::LightKind::Point => None,
            w::LightKind::Directional { direction } | w::LightKind::Spot { direction, .. } => Some(direction.into()),
        })
    }
    #[setter]
    fn set_light_direction(&self, py: Python<'_>, new: V3) -> PyResult<()> {
        self.with(py, |o| match &mut o.light_kind {
            w::LightKind::Point => Err(value("Point lights have no direction".into())),
            w::LightKind::Directional { direction } | w::LightKind::Spot { direction, .. } => {
                *direction = new.into();
                Ok(())
            }
        })
    }

    // --- material ---

    /// "phong", "pbr" or "unlit".
    #[getter]
    fn shading(&self, py: Python<'_>) -> &'static str {
        names::shading_name(self.with(py, |o| o.material.shading))
    }
    #[setter]
    fn set_shading(&self, py: Python<'_>, shading: &str) -> PyResult<()> {
        let shading = names::shading(shading).map_err(value)?;
        self.with(py, |o| o.material.shading = shading);
        Ok(())
    }

    /// Switches to PBR shading with these values.
    #[pyo3(signature = (metallic, roughness))]
    fn set_pbr(&self, py: Python<'_>, metallic: f32, roughness: f32) {
        self.with(py, |o| o.material = w::Material::pbr(metallic, roughness));
    }

    /// One of the classic OpenGL materials: "gold", "chrome", "red_plastic", "cyan_rubber"...
    fn set_material_preset(&self, py: Python<'_>, preset: &str) -> PyResult<()> {
        let preset = names::material_preset(preset).map_err(value)?;
        self.with(py, |o| o.set_material_preset(preset));
        Ok(())
    }

    #[getter]
    fn metallic(&self, py: Python<'_>) -> f32 {
        self.with(py, |o| o.material.metallic)
    }
    #[setter]
    fn set_metallic(&self, py: Python<'_>, v: f32) {
        self.with(py, |o| o.material.metallic = v);
    }

    #[getter]
    fn roughness(&self, py: Python<'_>) -> f32 {
        self.with(py, |o| o.material.roughness)
    }
    #[setter]
    fn set_roughness(&self, py: Python<'_>, v: f32) {
        self.with(py, |o| o.material.roughness = v);
    }

    #[getter]
    fn ao(&self, py: Python<'_>) -> f32 {
        self.with(py, |o| o.material.ao)
    }
    #[setter]
    fn set_ao(&self, py: Python<'_>, v: f32) {
        self.with(py, |o| o.material.ao = v);
    }

    #[getter]
    fn shininess(&self, py: Python<'_>) -> f32 {
        self.with(py, |o| o.material.shininess)
    }
    #[setter]
    fn set_shininess(&self, py: Python<'_>, v: f32) {
        self.with(py, |o| o.material.shininess = v);
    }

    #[getter]
    fn specular(&self, py: Python<'_>) -> V3 {
        self.with(py, |o| o.material.specular.into())
    }
    #[setter]
    fn set_specular(&self, py: Python<'_>, v: V3) {
        self.with(py, |o| o.material.specular = v.into());
    }

    #[getter]
    fn emission_strength(&self, py: Python<'_>) -> f32 {
        self.with(py, |o| o.material.emission_strength)
    }
    #[setter]
    fn set_emission_strength(&self, py: Python<'_>, v: f32) {
        self.with(py, |o| o.material.emission_strength = v);
    }

    /// Texture maps; set one to None to remove it.
    #[setter]
    fn set_normal_map(&self, py: Python<'_>, t: Option<Texture>) {
        self.with(py, |o| o.material.normal_map = t.map(|t| t.id));
    }
    #[setter]
    fn set_specular_map(&self, py: Python<'_>, t: Option<Texture>) {
        self.with(py, |o| o.material.specular_map = t.map(|t| t.id));
    }
    #[setter]
    fn set_emission_map(&self, py: Python<'_>, t: Option<Texture>) {
        self.with(py, |o| o.material.emission_map = t.map(|t| t.id));
    }
}

// ---------------------------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------------------------

#[pyclass(unsendable, module = "wrath")]
struct Text {
    engine: Py<Engine>,
    id: w::TextId,
}

impl Text {
    fn with<R>(&self, py: Python<'_>, f: impl FnOnce(&mut w::Text) -> R) -> R {
        with_engine(&self.engine, py, |engine| f(engine.text(self.id)))
    }
}

#[pymethods]
impl Text {
    #[getter]
    fn content(&self, py: Python<'_>) -> String {
        self.with(py, |t| t.content().to_string())
    }
    #[setter]
    fn set_content(&self, py: Python<'_>, content: &str) -> PyResult<()> {
        with_engine(&self.engine, py, |e| e.set_text(self.id, content)).map_err(runtime)
    }

    /// "left", "center" or "right".
    #[getter]
    fn align(&self, py: Python<'_>) -> &'static str {
        names::text_align_name(self.with(py, |t| t.align()))
    }
    #[setter]
    fn set_align(&self, py: Python<'_>, align: &str) -> PyResult<()> {
        let align = names::text_align(align).map_err(value)?;
        with_engine(&self.engine, py, |e| e.set_text_align(self.id, align)).map_err(runtime)
    }

    #[getter]
    fn position(&self, py: Python<'_>) -> V3 {
        self.with(py, |t| t.transform.position.into())
    }
    #[setter]
    fn set_position(&self, py: Python<'_>, position: V3) {
        self.with(py, |t| t.transform.position = position.into());
    }

    /// The height of a line; on screen, 2.0 is the whole window.
    #[getter]
    fn size(&self, py: Python<'_>) -> f32 {
        self.with(py, |t| t.transform.scale.y)
    }
    #[setter]
    fn set_size(&self, py: Python<'_>, size: f32) {
        self.with(py, |t| t.transform.scale = Vec3::splat(size));
    }

    #[getter]
    fn color(&self, py: Python<'_>) -> V4 {
        self.with(py, |t| t.color.into())
    }
    #[setter]
    fn set_color(&self, py: Python<'_>, color: V4) {
        self.with(py, |t| t.color = color.into());
    }

    #[getter]
    fn visible(&self, py: Python<'_>) -> bool {
        self.with(py, |t| t.visible)
    }
    #[setter]
    fn set_visible(&self, py: Python<'_>, visible: bool) {
        self.with(py, |t| t.visible = visible);
    }

    #[getter]
    fn screen(&self, py: Python<'_>) -> bool {
        self.with(py, |t| t.screen)
    }
    #[setter]
    fn set_screen(&self, py: Python<'_>, screen: bool) {
        self.with(py, |t| t.screen = screen);
    }
}

// ---------------------------------------------------------------------------------------------
// Camera
// ---------------------------------------------------------------------------------------------

#[pyclass(unsendable, module = "wrath")]
struct Camera {
    engine: Py<Engine>,
}

impl Camera {
    fn with<R>(&self, py: Python<'_>, f: impl FnOnce(&mut w::Camera) -> R) -> R {
        with_engine(&self.engine, py, |engine| f(&mut engine.camera))
    }
}

#[pymethods]
impl Camera {
    #[getter]
    fn position(&self, py: Python<'_>) -> V3 {
        self.with(py, |c| c.position.into())
    }
    #[setter]
    fn set_position(&self, py: Python<'_>, position: V3) {
        self.with(py, |c| c.position = position.into());
    }

    /// The direction the camera looks; set yaw/pitch or call look_at instead to change it.
    #[getter]
    fn front(&self, py: Python<'_>) -> V3 {
        self.with(py, |c| c.front.into())
    }

    /// Degrees; -90 looks down -Z.
    #[getter]
    fn yaw(&self, py: Python<'_>) -> f32 {
        self.with(py, |c| c.yaw)
    }
    #[setter]
    fn set_yaw(&self, py: Python<'_>, yaw: f32) {
        self.with(py, |c| {
            c.yaw = yaw;
            c.update_front();
        });
    }

    #[getter]
    fn pitch(&self, py: Python<'_>) -> f32 {
        self.with(py, |c| c.pitch)
    }
    #[setter]
    fn set_pitch(&self, py: Python<'_>, pitch: f32) {
        self.with(py, |c| {
            c.pitch = pitch.clamp(-89.0, 89.0);
            c.update_front();
        });
    }

    /// Points the camera at a spot.
    fn look_at(&self, py: Python<'_>, target: V3) {
        self.with(py, |c| {
            let Some(front) = (Vec3::from(target) - c.position).try_normalize() else { return };
            c.pitch = front.y.asin().to_degrees().clamp(-89.0, 89.0);
            c.yaw = front.z.atan2(front.x).to_degrees();
            c.update_front();
        });
    }

    /// Vertical field of view in degrees.
    #[getter]
    fn fov(&self, py: Python<'_>) -> f32 {
        self.with(py, |c| c.fov)
    }
    #[setter]
    fn set_fov(&self, py: Python<'_>, fov: f32) {
        self.with(py, |c| c.fov = fov);
    }

    /// fly_camera's speed in units per second.
    #[getter]
    fn speed(&self, py: Python<'_>) -> f32 {
        self.with(py, |c| c.speed)
    }
    #[setter]
    fn set_speed(&self, py: Python<'_>, speed: f32) {
        self.with(py, |c| c.speed = speed);
    }

    #[getter]
    fn sensitivity(&self, py: Python<'_>) -> f32 {
        self.with(py, |c| c.sensitivity)
    }
    #[setter]
    fn set_sensitivity(&self, py: Python<'_>, sensitivity: f32) {
        self.with(py, |c| c.sensitivity = sensitivity);
    }

    /// The visible height for an orthographic camera, or None for perspective.
    #[getter]
    fn orthographic(&self, py: Python<'_>) -> Option<f32> {
        self.with(py, |c| c.orthographic)
    }
    #[setter]
    fn set_orthographic(&self, py: Python<'_>, height: Option<f32>) {
        self.with(py, |c| c.orthographic = height);
    }
}

// ---------------------------------------------------------------------------------------------
// Render settings
// ---------------------------------------------------------------------------------------------

/// The renderer's switches: `engine.render.bloom = True`, `engine.render.exposure = 1.5`...
#[pyclass(unsendable, module = "wrath")]
struct RenderSettings {
    engine: Py<Engine>,
}

#[pymethods]
impl RenderSettings {
    fn __getattr__(&self, py: Python<'_>, name: &str) -> PyResult<Py<PyAny>> {
        let setting = names::render_setting(name).ok_or_else(|| PyAttributeError::new_err(format!("No render setting {name:?}")))?;
        with_engine(&self.engine, py, |e| {
            let r = &mut e.render;
            Ok(match setting {
                names::Setting::Bool(field) => (*field(r)).into_pyobject(py)?.to_owned().into_any().unbind(),
                names::Setting::Float(field) => (*field(r)).into_pyobject(py)?.into_any().unbind(),
                names::Setting::Int(field) => (*field(r)).into_pyobject(py)?.into_any().unbind(),
                names::Setting::ToneMapping => names::tone_mapping_name(r.tone_mapping).into_pyobject(py)?.into_any().unbind(),
            })
        })
    }

    fn __setattr__(&self, py: Python<'_>, name: &str, v: &Bound<'_, PyAny>) -> PyResult<()> {
        let setting = names::render_setting(name).ok_or_else(|| PyAttributeError::new_err(format!("No render setting {name:?}")))?;
        let tone_mapping = match setting {
            names::Setting::ToneMapping => Some(names::tone_mapping(&v.extract::<String>()?).map_err(value)?),
            _ => None,
        };
        let (b, f, i) = (v.extract::<bool>(), v.extract::<f32>(), v.extract::<u32>());
        with_engine(&self.engine, py, |e| {
            let r = &mut e.render;
            match setting {
                names::Setting::Bool(field) => *field(r) = b?,
                names::Setting::Float(field) => *field(r) = f?,
                names::Setting::Int(field) => *field(r) = i?,
                names::Setting::ToneMapping => r.tone_mapping = tone_mapping.unwrap(),
            }
            Ok(())
        })
    }
}

#[pymodule]
fn wrath(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Engine>()?;
    m.add_class::<Object>()?;
    m.add_class::<Text>()?;
    m.add_class::<Camera>()?;
    m.add_class::<RenderSettings>()?;
    m.add_class::<Texture>()?;
    m.add_class::<Font>()?;
    m.add_class::<Sound>()?;
    Ok(())
}
