use crate::tiles::Tiles;
use glow::{HasContext, PixelUnpackData};
use khronos_egl as egl;
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::reexports::client::{Connection, Proxy};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::Path;
use wayland_egl::WlEglSurface;
use zestwall_engine::film::Planes;
use zestwall_engine::{Area, SCENE_FLOATS, SHADER, SPRITE_FLOATS, drawings};

const PLATFORM_WAYLAND: egl::Enum = 0x31D8;
const PIECE: &str = include_str!(concat!(env!("OUT_DIR"), "/piece.glsl"));
const BUFFER_AGE: egl::Int = 0x313D;
const MOST_PAST: usize = 4;
const PIXEL: &str = include_str!(concat!(env!("OUT_DIR"), "/pixel.glsl"));
const HAZE: &str = include_str!(concat!(env!("OUT_DIR"), "/haze.glsl"));
const FLAKE: &str = include_str!(concat!(env!("OUT_DIR"), "/flake.glsl"));
const SPECK: &str = include_str!(concat!(env!("OUT_DIR"), "/speck.glsl"));

const VENDORS: &str = "__EGL_VENDOR_LIBRARY_FILENAMES";
const VENDOR_FOLDERS: [&str; 2] = ["/etc/glvnd/egl_vendor.d", "/usr/share/glvnd/egl_vendor.d"];

type Library = egl::DynamicInstance<egl::EGL1_5>;

fn drivers(cards: &Path) -> Vec<String> {
    let Ok(cards) = std::fs::read_dir(cards) else {
        return Vec::new();
    };
    cards
        .flatten()
        .filter(|card| {
            let name = card.file_name();
            let name = name.to_string_lossy();
            name.strip_prefix("card")
                .is_some_and(|number| number.bytes().all(|digit| digit.is_ascii_digit()))
        })
        .filter_map(|card| {
            let driver = card.path().join("device/driver").canonicalize().ok()?;
            Some(driver.file_name()?.to_string_lossy().into_owned())
        })
        .collect()
}

fn vendors(folders: &[&Path], drivers: &[String]) -> Option<String> {
    let nvidia = drivers.first()? == "nvidia";
    if drivers.iter().any(|driver| (driver == "nvidia") != nvidia) {
        return None;
    }
    let mut files = Vec::new();
    for folder in folders {
        for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = file.path();
            let fits = std::fs::read_to_string(&path)
                .is_ok_and(|text| text.contains("libEGL_nvidia") == nvidia);
            if fits && path.extension().is_some_and(|ending| ending == "json") {
                files.push(path.to_str()?.to_owned());
            }
        }
    }
    files.sort();
    (!files.is_empty()).then(|| files.join(":"))
}

pub fn choose_driver() {
    if std::env::var_os(VENDORS).is_some() {
        return;
    }
    let folders = VENDOR_FOLDERS.map(Path::new);
    if let Some(vendors) = vendors(&folders, &drivers(Path::new("/sys/class/drm"))) {
        unsafe { std::env::set_var(VENDORS, vendors) };
    }
}

type SwapParts =
    unsafe extern "system" fn(*mut c_void, *mut c_void, *const egl::Int, egl::Int) -> egl::Boolean;

pub struct Renderer {
    egl: Library,
    display: egl::Display,
    config: egl::Config,
    context: egl::Context,
    knows_age: bool,
    swap_parts: Option<SwapParts>,
    gl: Option<Painter>,
}

struct Painter {
    gl: glow::Context,
    scene: glow::Program,
    haze: glow::Program,
    flakes: glow::Program,
    pieces: glow::VertexArray,
    piece_data: glow::Buffer,
    sprites: glow::VertexArray,
    sprite_data: glow::Buffer,
    uniform: glow::Buffer,
    empty: glow::Texture,
    water: Moving,
    gas: Moving,
    drawings: Option<glow::Texture>,
}

#[derive(Clone, Copy)]
struct Moving {
    texture: glow::Texture,
    size: (u32, u32),
    inner: u32,
    outer: u32,
}

pub struct Canvas {
    surface: egl::Surface,
    window: WlEglSurface,
    size: (i32, i32),
    past: VecDeque<Past>,
}

struct Past {
    number: u64,
    tiles: Tiles,
}

impl Canvas {
    fn changed(&self, age: usize, now: &Past) -> Option<Tiles> {
        let past = self.past.get(age.checked_sub(1)?)?;
        (past.number == now.number)
            .then(|| past.tiles.with(&now.tiles))
            .flatten()
    }

    pub fn is_same(&self, shown: &Shown<'_>) -> bool {
        self.past.front().is_some_and(|past| {
            past.number == shown.sheet.number
                && past.tiles.is_empty()
                && shown.tiles(self.size).is_empty()
        })
    }
}

pub struct Sheet {
    textures: Vec<glow::Texture>,
    size: (u32, u32),
    pub number: u64,
}

impl Sheet {
    pub fn is_film(&self) -> bool {
        self.textures.len() == 3
    }
}

pub struct Shown<'a> {
    pub sheet: &'a Sheet,
    pub part: [f32; 4],
    pub spot: [f32; 4],
    pub size: [f32; 2],
    pub waves: Option<Area>,
    pub gas: Option<(Area, [f32; 4])>,
    pub sprites: &'a [u8],
}

impl Shown<'_> {
    fn scale(&self, size: (i32, i32)) -> f32 {
        size.0 as f32 / self.size[0].max(1.0)
    }

    fn tiles(&self, size: (i32, i32)) -> Tiles {
        let scale = self.scale(size);
        let mut tiles = Tiles::new(size);
        for area in [self.waves, self.gas.map(|(area, _)| area)]
            .into_iter()
            .flatten()
        {
            tiles.mark(area, scale);
        }
        tiles.mark_sprites(self.sprites, scale);
        tiles
    }
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

impl Renderer {
    pub fn new(connection: &Connection) -> Result<Self, String> {
        debug_assert!(!SHADER.is_empty());
        let egl = unsafe { Library::load_required() }.map_err(text)?;
        let native = connection.backend().display_ptr().cast();
        let display =
            unsafe { egl.get_platform_display(PLATFORM_WAYLAND, native, &[egl::ATTRIB_NONE]) }
                .map_err(text)?;
        egl.initialize(display).map_err(text)?;
        egl.bind_api(egl::OPENGL_ES_API).map_err(text)?;
        let wanted = [
            egl::SURFACE_TYPE,
            egl::WINDOW_BIT,
            egl::RENDERABLE_TYPE,
            egl::OPENGL_ES3_BIT,
            egl::RED_SIZE,
            8,
            egl::GREEN_SIZE,
            8,
            egl::BLUE_SIZE,
            8,
            egl::NONE,
        ];
        let config = egl
            .choose_first_config(display, &wanted)
            .map_err(text)?
            .ok_or("the graphics driver has no fitting format")?;
        let version = [
            egl::CONTEXT_MAJOR_VERSION,
            3,
            egl::CONTEXT_MINOR_VERSION,
            1,
            egl::NONE,
        ];
        let context = egl
            .create_context(display, config, None, &version)
            .map_err(|error| format!("OpenGL ES 3.1 is not there: {error}"))?;
        let known = egl
            .query_string(Some(display), egl::EXTENSIONS)
            .map(|known| known.to_string_lossy().into_owned())
            .unwrap_or_default();
        let has = |name: &str| known.split(' ').any(|known| known == name);
        let knows_age = has("EGL_EXT_buffer_age") || has("EGL_KHR_partial_update");
        let swap_parts = [
            (
                "EGL_KHR_swap_buffers_with_damage",
                "eglSwapBuffersWithDamageKHR",
            ),
            (
                "EGL_EXT_swap_buffers_with_damage",
                "eglSwapBuffersWithDamageEXT",
            ),
        ]
        .into_iter()
        .find(|(extension, _)| has(extension))
        .and_then(|(_, name)| egl.get_proc_address(name))
        .map(|found| unsafe { std::mem::transmute::<extern "system" fn(), SwapParts>(found) });
        Ok(Self {
            egl,
            display,
            config,
            context,
            knows_age,
            swap_parts,
            gl: None,
        })
    }

    pub fn canvas(&mut self, surface: &WlSurface, size: (i32, i32)) -> Result<Canvas, String> {
        let window = WlEglSurface::new(surface.id(), size.0, size.1).map_err(text)?;
        let made = unsafe {
            self.egl.create_platform_window_surface(
                self.display,
                self.config,
                window.ptr().cast_mut(),
                &[egl::ATTRIB_NONE],
            )
        }
        .map_err(text)?;
        let canvas = Canvas {
            surface: made,
            window,
            size,
            past: VecDeque::new(),
        };
        self.choose(&canvas)?;
        self.egl.swap_interval(self.display, 0).map_err(text)?;
        if self.gl.is_none() {
            let gl = unsafe {
                glow::Context::from_loader_function(|name| {
                    self.egl
                        .get_proc_address(name)
                        .map_or(std::ptr::null(), |found| found as *const _)
                })
            };
            self.gl = Some(unsafe { Painter::new(gl) }?);
        }
        Ok(canvas)
    }

    pub fn resize(&self, canvas: &mut Canvas, size: (i32, i32)) {
        if canvas.size != size {
            canvas.window.resize(size.0, size.1, 0, 0);
            canvas.size = size;
            canvas.past.clear();
        }
    }

    fn choose(&self, canvas: &Canvas) -> Result<(), String> {
        let surface = Some(canvas.surface);
        self.egl
            .make_current(self.display, surface, surface, Some(self.context))
            .map_err(text)
    }

    pub fn remove(&self, canvas: Canvas) {
        let _ = self
            .egl
            .make_current(self.display, None, None, Some(self.context))
            .or_else(|_| self.egl.make_current(self.display, None, None, None));
        let _ = self.egl.destroy_surface(self.display, canvas.surface);
        drop(canvas.window);
    }

    fn painter(&mut self) -> Result<&mut Painter, String> {
        self.gl
            .as_mut()
            .ok_or_else(|| "nothing is drawn yet".to_owned())
    }

    pub fn picture(&mut self, width: u32, height: u32, pixels: &[u8]) -> Result<Sheet, String> {
        let painter = self.painter()?;
        let texture = unsafe { painter.texture(glow::RGB8, glow::RGB, (width, height), pixels) }?;
        Ok(Sheet {
            textures: vec![texture],
            size: (width, height),
            number: 0,
        })
    }

    pub fn film(
        &mut self,
        sheet: &mut Option<Sheet>,
        planes: &Planes,
        number: u64,
    ) -> Result<(), String> {
        let painter = self.painter()?;
        let size = (planes.width, planes.height);
        if let Some(sheet) = sheet
            && sheet.size == size
        {
            for (texture, plane) in sheet.textures.iter().zip(planes.parts()) {
                let size = (plane.width, plane.height);
                unsafe {
                    painter.refill(*texture, glow::RED, glow::UNSIGNED_BYTE, size, plane.data)
                };
            }
            sheet.number = number;
            return Ok(());
        }
        let mut textures = Vec::with_capacity(3);
        for plane in planes.parts() {
            let size = (plane.width, plane.height);
            textures.push(unsafe { painter.texture(glow::R8, glow::RED, size, plane.data) }?);
        }
        let old = sheet.replace(Sheet {
            textures,
            size,
            number,
        });
        if let Some(old) = old {
            self.forget(old);
        }
        Ok(())
    }

    pub fn forget(&mut self, sheet: Sheet) {
        if let Some(painter) = &self.gl {
            for texture in sheet.textures {
                unsafe { painter.gl.delete_texture(texture) };
            }
        }
    }

    pub fn water(&mut self, size: (u32, u32), heights: &[u8]) -> Result<(), String> {
        let painter = self.painter()?;
        unsafe { painter.water = painter.fill(painter.water, size, heights) };
        Ok(())
    }

    pub fn gas(&mut self, size: (u32, u32), colours: &[u8]) -> Result<(), String> {
        let painter = self.painter()?;
        unsafe { painter.gas = painter.fill(painter.gas, size, colours) };
        Ok(())
    }

    pub fn load_drawings(&mut self) -> Result<(), String> {
        let painter = self.painter()?;
        if painter.drawings.is_none() {
            unsafe { painter.load_drawings() }?;
        }
        Ok(())
    }

    pub fn draw(&mut self, canvas: &mut Canvas, shown: &Shown<'_>) -> Result<(), String> {
        self.choose(canvas)?;
        let size = canvas.size;
        let now = Past {
            number: shown.sheet.number,
            tiles: shown.tiles(size),
        };
        let age = if self.knows_age {
            self.egl
                .query_surface(self.display, canvas.surface, BUFFER_AGE)
                .unwrap_or(0)
        } else {
            0
        };
        let everything = [0, 0, size.0, size.1];
        let stale = canvas
            .changed(usize::try_from(age).unwrap_or(0), &now)
            .map_or_else(|| vec![everything], |tiles| tiles.pieces());
        let painter = self.painter()?;
        unsafe { painter.draw(size, shown, &stale) };
        let changed = canvas.changed(1, &now).map(|tiles| tiles.pieces());
        canvas.past.truncate(MOST_PAST - 1);
        canvas.past.push_front(now);
        let Some((swap, changed)) = self
            .swap_parts
            .zip(changed.filter(|parts| !parts.is_empty()))
        else {
            return self
                .egl
                .swap_buffers(self.display, canvas.surface)
                .map_err(text);
        };
        let parts: Vec<egl::Int> = changed
            .iter()
            .flat_map(|[left, top, width, height]| [*left, size.1 - top - height, *width, *height])
            .collect();
        let count = changed.len() as egl::Int;
        let swapped = unsafe {
            swap(
                self.display.as_ptr(),
                canvas.surface.as_ptr(),
                parts.as_ptr(),
                count,
            )
        };
        if swapped == egl::TRUE {
            Ok(())
        } else {
            Err(self.egl.get_error().map_or_else(
                || "the picture is not shown".to_owned(),
                |error| error.to_string(),
            ))
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        self.gl = None;
        let _ = self.egl.make_current(self.display, None, None, None);
        let _ = self.egl.destroy_context(self.display, self.context);
        let _ = self.egl.terminate(self.display);
    }
}

impl Painter {
    unsafe fn new(gl: glow::Context) -> Result<Self, String> {
        unsafe {
            let scene = program(&gl, PIECE, PIXEL)?;
            let haze = program(&gl, PIECE, HAZE)?;
            let flakes = program(&gl, FLAKE, SPECK)?;
            let pieces = gl.create_vertex_array()?;
            let piece_data = gl.create_buffer()?;
            gl.bind_vertex_array(Some(pieces));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(piece_data));
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 4, glow::FLOAT, false, 16, 0);
            gl.vertex_attrib_divisor(0, 1);
            let sprites = gl.create_vertex_array()?;
            let sprite_data = gl.create_buffer()?;
            gl.bind_vertex_array(Some(sprites));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(sprite_data));
            for place in 0..3 {
                gl.enable_vertex_attrib_array(place);
                gl.vertex_attrib_pointer_f32(
                    place,
                    4,
                    glow::FLOAT,
                    false,
                    SPRITE_FLOATS as i32 * 4,
                    place as i32 * 16,
                );
                gl.vertex_attrib_divisor(place, 1);
            }
            let uniform = gl.create_buffer()?;
            gl.bind_buffer(glow::UNIFORM_BUFFER, Some(uniform));
            gl.buffer_data_size(
                glow::UNIFORM_BUFFER,
                SCENE_FLOATS as i32 * 4,
                glow::DYNAMIC_DRAW,
            );
            gl.bind_buffer_base(glow::UNIFORM_BUFFER, 0, Some(uniform));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            let empty = gl.create_texture()?;
            let moving = |inner: u32, outer: u32| {
                gl.create_texture().map(|texture| Moving {
                    texture,
                    size: (0, 0),
                    inner,
                    outer,
                })
            };
            let water = moving(glow::R16F, glow::RED)?;
            let gas = moving(glow::RGBA16F, glow::RGBA)?;
            let mut painter = Self {
                gl,
                scene,
                haze,
                flakes,
                pieces,
                piece_data,
                sprites,
                sprite_data,
                uniform,
                empty,
                water,
                gas,
                drawings: None,
            };
            painter.shape(empty, glow::RGB8, glow::RGB, (1, 1), &[0; 3]);
            painter.water = painter.fill(water, (1, 1), &[0; 2]);
            painter.gas = painter.fill(gas, (1, 1), &[0; 8]);
            Ok(painter)
        }
    }

    unsafe fn shape(
        &self,
        texture: glow::Texture,
        inner: u32,
        outer: u32,
        size: (u32, u32),
        pixels: &[u8],
    ) {
        let gl = &self.gl;
        let kind = if matches!(inner, glow::R16F | glow::RGBA16F) {
            glow::HALF_FLOAT
        } else {
            glow::UNSIGNED_BYTE
        };
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for (name, choice) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, choice as i32);
            }
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                inner as i32,
                size.0 as i32,
                size.1 as i32,
                0,
                outer,
                kind,
                PixelUnpackData::Slice(Some(pixels)),
            );
        }
    }

    unsafe fn texture(
        &self,
        inner: u32,
        outer: u32,
        size: (u32, u32),
        pixels: &[u8],
    ) -> Result<glow::Texture, String> {
        unsafe {
            let texture = self.gl.create_texture()?;
            self.shape(texture, inner, outer, size, pixels);
            Ok(texture)
        }
    }

    unsafe fn refill(
        &self,
        texture: glow::Texture,
        outer: u32,
        kind: u32,
        size: (u32, u32),
        pixels: &[u8],
    ) {
        unsafe {
            self.gl.active_texture(glow::TEXTURE0);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            self.gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                0,
                0,
                size.0 as i32,
                size.1 as i32,
                outer,
                kind,
                PixelUnpackData::Slice(Some(pixels)),
            );
        }
    }

    unsafe fn load_drawings(&mut self) -> Result<(), String> {
        let levels = drawings();
        let gl = &self.gl;
        unsafe {
            let texture = gl.create_texture()?;
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for (name, choice) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, choice as i32);
            }
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAX_LEVEL,
                levels.len() as i32 - 1,
            );
            for (number, level) in levels.iter().enumerate() {
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    number as i32,
                    glow::RGBA8 as i32,
                    level.size.0 as i32,
                    level.size.1 as i32,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    PixelUnpackData::Slice(Some(&level.pixels)),
                );
            }
            self.drawings = Some(texture);
        }
        Ok(())
    }

    unsafe fn fill(&self, moving: Moving, size: (u32, u32), pixels: &[u8]) -> Moving {
        let Moving {
            texture,
            inner,
            outer,
            ..
        } = moving;
        unsafe {
            if moving.size == size {
                self.refill(texture, outer, glow::HALF_FLOAT, size, pixels);
            } else {
                self.shape(texture, inner, outer, size, pixels);
            }
        }
        Moving { size, ..moving }
    }

    unsafe fn draw(&mut self, size: (i32, i32), shown: &Shown<'_>, stale: &[[i32; 4]]) {
        let gl = &self.gl;
        let mut values = [0.0_f32; SCENE_FLOATS];
        values[..4].copy_from_slice(&shown.part);
        values[4..8].copy_from_slice(&shown.spot);
        values[8..10].copy_from_slice(&shown.size);
        values[11] = 1.0;
        values[12] = f32::from(u8::from(shown.sheet.is_film()));
        values[14] = f32::from(u8::from(shown.waves.is_some()));
        values[15] = shown.scale(size);
        values[16..].copy_from_slice(&shown.gas.map(|(_, spot)| spot).unwrap_or_default());
        let mut pieces = Vec::with_capacity(stale.len() * 16);
        for [left, top, width, height] in stale {
            for (part, side) in [
                (left, size.0),
                (top, size.1),
                (width, size.0),
                (height, size.1),
            ] {
                pieces.extend_from_slice(&(*part as f32 / side as f32).to_ne_bytes());
            }
        }
        let count = stale.len() as i32;
        let mut bytes = [0; SCENE_FLOATS * 4];
        for (place, float) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(values) {
            place.copy_from_slice(&float.to_ne_bytes());
        }
        unsafe {
            gl.viewport(0, 0, size.0, size.1);
            gl.bind_buffer(glow::UNIFORM_BUFFER, Some(self.uniform));
            gl.buffer_sub_data_u8_slice(glow::UNIFORM_BUFFER, 0, &bytes);
            let sheets = &shown.sheet.textures;
            let texture = |at: usize| sheets.get(at).copied().unwrap_or(self.empty);
            for (unit, texture) in [
                (2, texture(0)),
                (3, texture(1)),
                (4, texture(2)),
                (5, self.water.texture),
                (6, self.gas.texture),
                (7, self.drawings.unwrap_or(self.empty)),
            ] {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            }
            gl.disable(glow::BLEND);
            gl.use_program(Some(self.scene));
            gl.bind_vertex_array(Some(self.pieces));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.piece_data));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &pieces, glow::STREAM_DRAW);
            gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, count);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            if shown.gas.is_some() {
                gl.enable(glow::BLEND);
                gl.use_program(Some(self.haze));
                gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, count);
            }
            let count = shown.sprites.len() / (SPRITE_FLOATS * 4);
            if count > 0 {
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.sprite_data));
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, shown.sprites, glow::STREAM_DRAW);
                gl.enable(glow::BLEND);
                gl.use_program(Some(self.flakes));
                gl.bind_vertex_array(Some(self.sprites));
                gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, count as i32);
            }
        }
    }
}

unsafe fn program(gl: &glow::Context, vertex: &str, pixel: &str) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program()?;
        for (kind, source) in [
            (glow::VERTEX_SHADER, vertex),
            (glow::FRAGMENT_SHADER, pixel),
        ] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, source);
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(format!(
                    "the graphics driver refuses a shader: {}",
                    gl.get_shader_info_log(shader)
                ));
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(format!(
                "the graphics driver refuses a shader: {}",
                gl.get_program_info_log(program)
            ));
        }
        Ok(program)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiles::shared;

    #[test]
    fn only_the_library_of_the_driver_in_use_is_chosen() {
        let folder = tempfile::tempdir().unwrap();
        for (file, library) in [
            ("10_nvidia.json", "libEGL_nvidia.so.0"),
            ("50_mesa.json", "libEGL_mesa.so.0"),
        ] {
            std::fs::write(folder.path().join(file), library).unwrap();
        }
        let chosen = |drivers: &[&str]| {
            let drivers: Vec<String> = drivers.iter().map(|name| (*name).to_owned()).collect();
            vendors(&[folder.path()], &drivers)
                .map(|path| path.rsplit('/').next().unwrap().to_owned())
        };
        assert_eq!(chosen(&["nvidia"]).as_deref(), Some("10_nvidia.json"));
        assert_eq!(chosen(&["amdgpu", "i915"]).as_deref(), Some("50_mesa.json"));
        assert_eq!(chosen(&["nvidia", "amdgpu"]), None);
        assert_eq!(chosen(&[]), None);
    }

    const PLATFORM_SURFACELESS: egl::Enum = 0x31DD;
    const SIZE: (i32, i32) = (320, 180);

    unsafe fn painter() -> Painter {
        unsafe {
            choose_driver();
            let egl = Library::load_required().unwrap();
            let display = egl
                .get_platform_display(
                    PLATFORM_SURFACELESS,
                    std::ptr::null_mut(),
                    &[egl::ATTRIB_NONE],
                )
                .unwrap();
            egl.initialize(display).unwrap();
            egl.bind_api(egl::OPENGL_ES_API).unwrap();
            let wanted = [
                egl::SURFACE_TYPE,
                egl::PBUFFER_BIT,
                egl::RENDERABLE_TYPE,
                egl::OPENGL_ES3_BIT,
                egl::NONE,
            ];
            let config = egl.choose_first_config(display, &wanted).unwrap().unwrap();
            let version = [
                egl::CONTEXT_MAJOR_VERSION,
                3,
                egl::CONTEXT_MINOR_VERSION,
                1,
                egl::NONE,
            ];
            let context = egl.create_context(display, config, None, &version).unwrap();
            egl.make_current(display, None, None, Some(context))
                .unwrap();
            let gl = glow::Context::from_loader_function(|name| {
                egl.get_proc_address(name)
                    .map_or(std::ptr::null(), |found| found as *const _)
            });
            std::mem::forget(egl);
            let painter = Painter::new(gl).unwrap();
            let gl = &painter.gl;
            let target = gl.create_texture().unwrap();
            gl.bind_texture(glow::TEXTURE_2D, Some(target));
            gl.tex_storage_2d(glow::TEXTURE_2D, 1, glow::RGBA8, SIZE.0, SIZE.1);
            let frame = gl.create_framebuffer().unwrap();
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(frame));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(target),
                0,
            );
            painter
        }
    }

    unsafe fn drawn(painter: &mut Painter, shown: &Shown<'_>) -> Vec<[u8; 4]> {
        let mut bytes = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
        unsafe {
            painter.draw(SIZE, shown, &[[0, 0, SIZE.0, SIZE.1]]);
            painter.gl.read_pixels(
                0,
                0,
                SIZE.0,
                SIZE.1,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut bytes)),
            );
            assert_eq!(painter.gl.get_error(), glow::NO_ERROR);
        }
        bytes.as_chunks::<4>().0.to_vec()
    }

    #[test]
    #[ignore = "needs a graphics card"]
    fn gas_and_particles_are_drawn_in_their_colours() {
        let size = zestwall_engine::Size::new(SIZE.0 as f32, SIZE.1 as f32);
        let area = zestwall_engine::Area::of(size);
        let settings = zestwall_engine::Settings {
            gas: true,
            particles: true,
            ..Default::default()
        };
        let mut effects = zestwall_engine::Effects::new(settings, size, 1);
        effects.paint([[1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.2, 0.2]]);
        let mut now = std::time::Instant::now();
        for step in 0..30 {
            now += std::time::Duration::from_millis(8);
            effects.point([40.0 + 8.0 * step as f32, 60.0], now);
            effects.advance(now);
        }
        let mut painter = unsafe { painter() };
        let blue = [0, 0, 120];
        let sheet = Sheet {
            textures: vec![
                unsafe { painter.texture(glow::RGB8, glow::RGB, (1, 1), &blue) }.unwrap(),
            ],
            size: (1, 1),
            number: 0,
        };
        let mut shown = Shown {
            sheet: &sheet,
            part: [0.0, 0.0, 1.0, 1.0],
            spot: [0.0, 0.0, 1.0, 1.0],
            size: [size.width, size.height],
            waves: None,
            gas: None,
            sprites: &[],
        };
        let red = |pixels: &[[u8; 4]]| pixels.iter().filter(|pixel| pixel[0] > 20).count();
        let bare = unsafe { drawn(&mut painter, &shown) };
        assert!(bare.iter().all(|pixel| *pixel == [0, 0, 120, 255]));
        let mut bytes = Vec::new();
        effects.gas_colours(&mut bytes);
        painter.gas = unsafe { painter.fill(painter.gas, effects.gas_grid().unwrap(), &bytes) };
        shown.gas = Some((effects.gas_area().unwrap(), effects.gas_spot(area)));
        let gas = unsafe { drawn(&mut painter, &shown) };
        assert!(red(&gas) > 2000, "{}", red(&gas));
        assert!(gas.iter().all(|pixel| pixel[1] < 20 && pixel[3] == 255));
        let row = |pixels: &[[u8; 4]], y: i32| {
            let from = ((SIZE.1 - 1 - y) * SIZE.0) as usize;
            red(&pixels[from..from + SIZE.0 as usize])
        };
        assert!(row(&gas, 60) > 100 && row(&gas, 170) == 0);
        shown.gas = None;
        let mut sprites = Vec::new();
        assert!(effects.sprites(area, &mut sprites) > 0);
        shown.sprites = &sprites;
        let sparks = unsafe { drawn(&mut painter, &shown) };
        assert!(red(&sparks) > 20);
        let settings = zestwall_engine::Settings {
            falling: zestwall_engine::Falling::Petals,
            amount: 4.0,
            ..Default::default()
        };
        let petals = zestwall_engine::Effects::new(settings, size, 1);
        assert!(petals.has_drawings() && !effects.has_drawings());
        let mut falling = Vec::new();
        petals.sprites(area, &mut falling);
        shown.sprites = &falling;
        unsafe { painter.load_drawings() }.unwrap();
        let petals = unsafe { drawn(&mut painter, &shown) };
        let pink = |pixel: &&[u8; 4]| pixel[0] > 150 && pixel[0] > pixel[1] && pixel[1] > 80;
        assert!(petals.iter().filter(pink).count() > 200);
        shown.sprites = &[];
        assert!(unsafe { drawn(&mut painter, &shown) } == bare);
    }

    #[test]
    #[ignore = "needs a graphics card"]
    fn changed_parts_make_the_same_picture_as_everything() {
        let desk = zestwall_engine::Size::new(SIZE.0 as f32 * 2.0, SIZE.1 as f32);
        let monitor = Area::new(0.0, 0.0, SIZE.0 as f32, SIZE.1 as f32);
        let settings = zestwall_engine::Settings {
            ripples: true,
            gas: true,
            particles: true,
            falling: zestwall_engine::Falling::Petals,
            amount: 0.6,
            ..Default::default()
        };
        let mut effects = zestwall_engine::Effects::new(settings, desk, 3);
        let mut now = std::time::Instant::now();
        let mut part = unsafe { painter() };
        unsafe { part.load_drawings() }.unwrap();
        let picture: Vec<u8> = (0..SIZE.0 * SIZE.1)
            .flat_map(|at| {
                let (x, y) = (at % SIZE.0, at / SIZE.0);
                [(x * 255 / SIZE.0) as u8, (y * 255 / SIZE.1) as u8, 90]
            })
            .collect();
        let size = (SIZE.0 as u32, SIZE.1 as u32);
        let sheet = Sheet {
            textures: vec![unsafe { part.texture(glow::RGB8, glow::RGB, size, &picture) }.unwrap()],
            size,
            number: 0,
        };
        let mut before: Option<Tiles> = None;
        let mut painted = 0;
        for step in 0..400 {
            now += std::time::Duration::from_millis(8);
            if (40..80).contains(&step) {
                effects.point([20.0 + 2.0 * (step - 40) as f32, 60.0], now);
            }
            effects.advance(now);
            let mut bytes = Vec::new();
            if effects.has_waves() {
                effects.heights(&mut bytes);
                part.water = unsafe { part.fill(part.water, effects.grid().unwrap(), &bytes) };
            }
            if effects.has_new_gas() {
                effects.gas_colours(&mut bytes);
                part.gas = unsafe { part.fill(part.gas, effects.gas_grid().unwrap(), &bytes) };
            }
            let mut sprites = Vec::new();
            effects.sprites(monitor, &mut sprites);
            let shown = Shown {
                sheet: &sheet,
                part: [0.0, 0.0, 1.0, 1.0],
                spot: effects.spot(monitor),
                size: [monitor.width, monitor.height],
                waves: effects.wave_area().and_then(|area| shared(area, monitor)),
                gas: effects
                    .gas_area()
                    .and_then(|area| shared(area, monitor))
                    .map(|area| (area, effects.gas_spot(monitor))),
                sprites: &sprites,
            };
            let tiles = shown.tiles(SIZE);
            let everything = vec![[0, 0, SIZE.0, SIZE.1]];
            let stale = before
                .as_ref()
                .and_then(|before| before.with(&tiles))
                .map_or(everything, |tiles| tiles.pieces());
            painted += stale.iter().map(|piece| piece[2] * piece[3]).sum::<i32>();
            let read = |painter: &Painter| {
                let mut bytes = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
                let slice = glow::PixelPackData::Slice(Some(&mut bytes));
                unsafe {
                    painter.gl.read_pixels(
                        0,
                        0,
                        SIZE.0,
                        SIZE.1,
                        glow::RGBA,
                        glow::UNSIGNED_BYTE,
                        slice,
                    );
                }
                bytes
            };
            unsafe { part.draw(SIZE, &shown, &stale) };
            let some = read(&part);
            if step % 10 == 9 {
                let all = unsafe { drawn(&mut part, &shown) };
                let far = some
                    .iter()
                    .zip(all.as_flattened())
                    .map(|(one, other)| one.abs_diff(*other))
                    .max();
                assert!(far <= Some(2), "{step}: {far:?}");
                before = None;
            } else {
                before = Some(tiles);
            }
        }
        assert!(painted < SIZE.0 * SIZE.1 * 360, "{painted}");
    }
}
