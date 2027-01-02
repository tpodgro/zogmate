//! Les flammes en volume : la carte graphique les calcule point par point, avec
//! le même programme que le client web (`assets/flamme.glsl`). Le feu de camp
//! aussi (`assets/feu.glsl`).

use super::flame::{Light, Volume};
use eframe::egui::{self, Pos2, Rect, vec2};
use eframe::egui_glow::{self, glow};
use glow::HasContext as _;
use std::sync::{Arc, Mutex};

const FLAME: &str = include_str!("../../../../assets/flamme.glsl");
const FIRE: &str = include_str!("../../../../assets/feu.glsl");

const VERTEX: &str = "
attribute vec2 a_at;
uniform vec2 u_place;
uniform vec4 u_axes, u_box;
varying vec2 v_at;
void main() {
  v_at = mix(u_box.xy, u_box.zw, a_at);
  gl_Position = vec4(u_place + v_at.x * u_axes.xy + v_at.y * u_axes.zw, 0.0, 1.0);
}";

struct Program {
    program: glow::Program,
    /// Où vont ses réglages : le pilote les cherche par leur nom, une fois pour toutes.
    inputs: Vec<(&'static str, glow::UniformLocation)>,
    vertices: glow::VertexArray,
    _corners: glow::Buffer,
}

impl Program {
    /// Rien si le programme ne se sert pas de ce réglage.
    fn at(&self, name: &str) -> Option<&glow::UniformLocation> {
        (self.inputs.iter().find(|(n, _)| *n == name)).map(|(_, at)| at)
    }
}

/// Tous les réglages de `flamme.glsl`, de `feu.glsl` et de `VERTEX`.
const INPUTS: [&str; 20] = [
    "u_place", "u_axes", "u_box", "u_tip", "u_bend", "u_root", "u_count", "u_body", "u_color",
    "u_sky", "u_fire", "u_power", "u_ends", "u_foot", "u_cut", "u_floor", "u_pixel", "u_time",
    "u_force", "u_bed",
];

struct Programs {
    flame: Program,
    fire: Program,
}

/// Les programmes, préparés à la première image. `Broken` : cette carte n'en veut
/// pas, et le lobby revient aux flammes à plat.
#[derive(Default)]
enum State {
    #[default]
    New,
    Ready(Programs),
    Broken,
}

/// Partagé entre l'interface et le dessin.
#[derive(Clone, Default)]
pub struct Solids(Arc<Mutex<State>>);

impl Solids {
    pub fn broken(&self) -> bool {
        self.0.lock().is_ok_and(|s| matches!(*s, State::Broken))
    }

    /// Une flamme à dessiner, dans l'ordre où on l'ajoute.
    pub fn flame(&self, v: Volume, light: Light, shown: f32) -> egui::PaintCallback {
        let [left, low, right, high] = v.around;
        let [across, up] = v.axes;
        let at = |x: f32, y: f32| v.center + (across * x + up * y) * v.unit;
        let corners = [
            at(left, high),
            at(right, high),
            at(left, low),
            at(right, low),
        ];
        let rect = Rect::from_points(&corners);
        self.callback(rect, move |gl, programs, info| unsafe {
            draw(gl, &programs.flame, (info, rect), &v, &light, shown);
        })
    }

    /// Le feu de camp, son pied en `at` : il remplit le rond `bed` et monte de `high`,
    /// en unités de la scène. Mêmes bords que `campfire` dans `scene.js`.
    pub fn fire(
        &self,
        at: Pos2,
        unit: f32,
        bed: [f32; 3],
        high: f32,
        time: f32,
        force: f32,
    ) -> egui::PaintCallback {
        let [wide, back, front] = bed;
        let (side, top, low) = (wide * 1.12, high * 1.05 + back * 0.7, front + 0.05);
        let rect = Rect::from_min_max(at - vec2(side, top) * unit, at + vec2(side, low) * unit);
        self.callback(rect, move |gl, programs, _| {
            let p = &programs.fire;
            unsafe {
                gl.use_program(Some(p.program));
                let up = 2.0 / (top + low);
                gl.uniform_2_f32(p.at("u_place"), 0.0, low * up - 1.0);
                gl.uniform_4_f32(p.at("u_axes"), 1.0 / side, 0.0, 0.0, up);
                gl.uniform_4_f32(p.at("u_box"), -side, -low, side, top);
                gl.uniform_4_f32(p.at("u_bed"), wide, back, front, high);
                gl.uniform_1_f32(p.at("u_time"), time);
                gl.uniform_1_f32(p.at("u_force"), force);
                square(gl, p);
            }
        })
    }

    fn callback(
        &self,
        rect: Rect,
        paint: impl Fn(&glow::Context, &Programs, &egui::PaintCallbackInfo) + Send + Sync + 'static,
    ) -> egui::PaintCallback {
        let state = self.0.clone();
        egui::PaintCallback {
            rect,
            callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
                let Ok(mut state) = state.lock() else { return };
                if matches!(*state, State::New) {
                    // Sûr : on est dans le fil du dessin, avec son contexte.
                    let gl = painter.gl();
                    let made = unsafe {
                        prepare(gl, FLAME, "flame").and_then(|flame| {
                            let fire = prepare(gl, FIRE, "fire")?;
                            Ok(Programs { flame, fire })
                        })
                    };
                    *state = match made {
                        Ok(p) => State::Ready(p),
                        Err(e) => {
                            tracing::warn!("flammes en volume indisponibles : {e}");
                            State::Broken
                        }
                    };
                }
                if let State::Ready(programs) = &*state {
                    paint(painter.gl(), programs, &info);
                }
            })),
        }
    }
}

/// `main` : la fonction du programme qui rend la couleur d'un point.
unsafe fn prepare(gl: &glow::Context, source: &str, main: &str) -> Result<Program, String> {
    // Sans eux, `glow` arrêterait l'application.
    let known = gl.version();
    if known.major < 3 && !(gl.supported_extensions()).contains("GL_ARB_vertex_array_object") {
        return Err(format!("OpenGL {}.{}", known.major, known.minor));
    }
    let version = egui_glow::ShaderVersion::get(gl);
    let modern = version.is_new_shader_interface();
    let head = |fragment: bool| {
        let mut out = version.version_declaration().to_owned();
        out += "\n#ifdef GL_ES\nprecision highp float;\n#endif\n";
        if modern {
            out += if fragment {
                "#define varying in\nout vec4 f_color;\n"
            } else {
                "#define attribute in\n#define varying out\n"
            };
        }
        out
    };
    let paint = if modern { "f_color" } else { "gl_FragColor" };
    let fragment = format!(
        "{}{source}\nvoid main() {{ {paint} = {main}(); }}",
        head(true)
    );
    let vertex = format!("{}{VERTEX}", head(false));
    unsafe {
        let program = gl.create_program()?;
        for (kind, source) in [
            (glow::VERTEX_SHADER, vertex),
            (glow::FRAGMENT_SHADER, fragment),
        ] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, &source);
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader);
        }
        gl.bind_attrib_location(program, 0, "a_at");
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }
        let inputs = (INPUTS.into_iter())
            .filter_map(|name| Some((name, gl.get_uniform_location(program, name)?)))
            .collect();
        let vertices = gl.create_vertex_array()?;
        gl.bind_vertex_array(Some(vertices));
        let corners = gl.create_buffer()?;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(corners));
        let square: Vec<u8> = [0.0f32, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0]
            .iter()
            .flat_map(|v| v.to_ne_bytes())
            .collect();
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &square, glow::STATIC_DRAW);
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 0, 0);
        gl.bind_vertex_array(None);
        Ok(Program {
            program,
            inputs,
            vertices,
            _corners: corners,
        })
    }
}

/// `viewport` d'egui couvre le rectangle de la flamme : on dessine dedans.
unsafe fn draw(
    gl: &glow::Context,
    p: &Program,
    (info, rect): (&egui::PaintCallbackInfo, Rect),
    v: &Volume,
    light: &Light,
    shown: f32,
) {
    let scale = egui::vec2(2.0, -2.0) / rect.size();
    let place = (v.center - rect.center()) * scale;
    let [across, up] = v.axes.map(|axis| axis * v.unit * scale);
    let (depth, rise) = if light.behind {
        (-0.9, 0.6)
    } else {
        (0.55, 0.6)
    };
    let fire = [light.fire.x, -light.fire.y * rise, depth];
    let color = [v.color.r(), v.color.g(), v.color.b()].map(|c| f32::from(c) / 255.0);
    unsafe {
        gl.use_program(Some(p.program));
        let four = |name: &str, [a, b, c, d]: [f32; 4]| {
            gl.uniform_4_f32(p.at(name), a, b, c, d);
        };
        let three = |name: &str, [a, b, c]: [f32; 3]| {
            gl.uniform_3_f32(p.at(name), a, b, c);
        };
        gl.uniform_2_f32(p.at("u_place"), place.x, place.y);
        four("u_axes", [across.x, across.y, up.x, up.y]);
        four("u_box", v.around);
        gl.uniform_4_f32_slice(p.at("u_tip"), v.tips.as_flattened());
        gl.uniform_4_f32_slice(p.at("u_bend"), v.bends.as_flattened());
        gl.uniform_4_f32_slice(p.at("u_root"), v.roots.as_flattened());
        gl.uniform_1_i32(p.at("u_count"), v.count as i32);
        four("u_body", [v.body[0], v.body[1], v.body[2], 0.0]);
        three("u_color", color);
        three("u_sky", light.sky);
        three("u_fire", fire);
        four("u_power", [light.day, light.warm, light.own, shown]);
        four("u_ends", v.ends[0]);
        four("u_foot", v.ends[1]);
        three("u_cut", v.cut);
        gl.uniform_1_f32(p.at("u_floor"), v.floor);
        let pixel = 1.0 / (v.unit * info.pixels_per_point);
        gl.uniform_1_f32(p.at("u_pixel"), pixel);
        square(gl, p);
    }
}

/// Remplit le rectangle avec le programme en place.
unsafe fn square(gl: &glow::Context, p: &Program) {
    unsafe {
        gl.bind_vertex_array(Some(p.vertices));
        gl.enable(glow::BLEND);
        gl.blend_equation(glow::FUNC_ADD);
        gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
        gl.disable(glow::CULL_FACE);
        gl.disable(glow::DEPTH_TEST);
        gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        gl.bind_vertex_array(None);
        gl.use_program(None);
    }
}
