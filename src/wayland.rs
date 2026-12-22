//! Fenêtre Wayland. La surface garde une taille fixe et transparente ; seule la coque
//! dessinée dedans change, ce qui évite tout aller-retour de redimensionnement. La région
//! d'entrée suit la coque : autour, les clics atteignent la barre et les fenêtres.

use crate::app::App;
use crate::ui::anim::Spring;
use crate::ui::paint::{Sheet, Shell, compose};
use crate::ui::theme::Theme;
use crate::ui::view::{self, EAR, Layer, MAX_HEIGHT, Scene};
use anyhow::{Context, Result};
use chrono::Local;
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, FrameCallbackData, Region};
use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::client::globals::GlobalList;
use smithay_client_toolkit::reexports::client::protocol::{wl_output, wl_pointer::WlPointer, wl_seat::WlSeat, wl_shm, wl_surface::WlSurface};
use smithay_client_toolkit::reexports::client::{Connection, Proxy, QueueHandle};
use smithay_client_toolkit::reexports::protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1};
use smithay_client_toolkit::reexports::protocols::wp::fractional_scale::v1::client::{wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, wp_fractional_scale_v1};
use smithay_client_toolkit::reexports::protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::pointer::cursor_shape::CursorShapeManager;
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::xdg::XdgShell;
use smithay_client_toolkit::shell::xdg::window::{Window, WindowConfigure, WindowDecorations, WindowHandler};
use smithay_client_toolkit::shm::slot::{Buffer, SlotPool};
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{delegate_dispatch2, delegate_registry, registry_handlers};
use std::time::Instant;

pub const APP_ID: &str = "io.github.ar_oxyo.Nacre";
const BTN_LEFT: u32 = 0x110;
const BTN_MIDDLE: u32 = 0x112;

/// Marque nos objets Wayland sans données propres.
pub struct Plain;

macro_rules! silent {
    ($($t:ty),*) => { $(
        impl Dispatch2<$t, App> for Plain {
            fn event(&self, _: &mut App, _: &$t, _: <$t as Proxy>::Event, _: &Connection, _: &QueueHandle<App>) {}
        }
    )* };
}
silent!(WpViewporter, WpViewport, WpFractionalScaleManagerV1);

impl Dispatch2<wp_fractional_scale_v1::WpFractionalScaleV1, App> for Plain {
    fn event(&self, app: &mut App, _: &wp_fractional_scale_v1::WpFractionalScaleV1, e: wp_fractional_scale_v1::Event, _: &Connection, _: &QueueHandle<App>) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = e {
            app.surface.set_scale(scale as f32 / 120.0);
            app.dirty = true;
        }
    }
}

/// Comment passer d'un calque au suivant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Full,
    /// « Réduire les animations » : un fondu bref, sans déplacement.
    Fade,
    None,
}

/// Coque en mouvement, en pixels physiques.
struct Motion {
    w: Spring,
    h: Spring,
    r: Spring,
    /// 0 = ancien calque, 1 = nouveau.
    fade: f32,
    /// Durée relative : refermer va plus vite qu'ouvrir.
    pace: f32,
    last: Option<Instant>,
}

pub struct Surface {
    registry: RegistryState,
    seats: SeatState,
    outputs: OutputState,
    shm: Shm,
    compositor: CompositorState,
    cursor: Option<CursorShapeManager>,
    pointer: Option<(WlPointer, Option<WpCursorShapeDeviceV1>)>,
    serial: u32,
    shape: Option<Shape>,
    window: Window,
    viewport: WpViewport,
    qh: QueueHandle<App>,
    pool: SlotPool,
    buffers: Vec<Buffer>,
    /// Taille logique.
    width: u32,
    scale: f32,
    configured: bool,
    frame_pending: bool,
    animating: bool,
    layer: Option<Layer>,
    previous: Option<Layer>,
    motion: Motion,
    /// Zone peinte par la dernière image, à effacer.
    painted: [i32; 4],
    /// Temps de dessin, avec `NACRE_STATS=1`.
    stats: Option<Vec<u32>>,
    born: Instant,
    shown: bool,
}

fn surface_width(notch: u32) -> u32 {
    notch + 2 * (EAR as u32 + 1)
}

impl Surface {
    pub fn new(globals: &GlobalList, qh: QueueHandle<App>, notch_width: u32, born: Instant) -> Result<Self> {
        let compositor = CompositorState::bind(globals, &qh).context("wl_compositor absent")?;
        let shell = XdgShell::bind(globals, &qh).context("xdg_shell absent")?;
        let shm = Shm::bind(globals, &qh).context("wl_shm absent")?;
        let viewporter: WpViewporter = globals.bind(&qh, 1..=1, Plain).context("wp_viewporter absent")?;
        let scaling: Option<WpFractionalScaleManagerV1> = globals.bind(&qh, 1..=1, Plain).ok();

        let surface = compositor.create_surface(&qh);
        let viewport = viewporter.get_viewport(&surface, &qh, Plain);
        if let Some(m) = &scaling {
            m.get_fractional_scale(&surface, &qh, Plain);
        }
        let window = shell.create_window(surface, WindowDecorations::None, &qh);
        window.set_title("Nacre");
        window.set_app_id(APP_ID);
        let width = surface_width(notch_width);
        let size = Some((width, MAX_HEIGHT as u32));
        window.set_min_size(size);
        window.set_max_size(size);
        window.commit();

        let pool = SlotPool::new((width as f32 * MAX_HEIGHT * 4.0 * 1.6) as usize, &shm)?;
        Ok(Self {
            registry: RegistryState::new(globals),
            seats: SeatState::new(globals, &qh),
            outputs: OutputState::new(globals, &qh),
            cursor: CursorShapeManager::bind(globals, &qh).ok(),
            shm,
            compositor,
            pointer: None,
            serial: 0,
            shape: None,
            window,
            viewport,
            qh,
            pool,
            buffers: Vec::new(),
            width,
            scale: 1.0,
            configured: false,
            frame_pending: false,
            animating: false,
            layer: None,
            previous: None,
            motion: Motion { w: Spring::new(0.0), h: Spring::new(0.0), r: Spring::new(0.0), fade: 1.0, pace: 1.0, last: None },
            painted: [0; 4],
            stats: std::env::var_os("NACRE_STATS").map(|_| Vec::new()),
            born,
            shown: false,
        })
    }

    fn set_scale(&mut self, scale: f32) {
        if scale > 0.0 && scale != self.scale {
            self.scale = scale;
            self.buffers.clear();
            // D'une échelle à l'autre, rien ne s'anime.
            self.layer = None;
        }
    }

    pub fn resize(&mut self, notch_width: u32) {
        let width = surface_width(notch_width);
        if width != self.width {
            self.width = width;
            let size = Some((width, MAX_HEIGHT as u32));
            self.window.set_min_size(size);
            self.window.set_max_size(size);
            self.buffers.clear();
            self.layer = None;
        }
    }

    pub fn layer(&self) -> Option<&Layer> {
        self.layer.as_ref()
    }

    /// Point de la surface vers point du calque affiché.
    pub fn to_layer(&self, at: Option<(f64, f64)>) -> Option<(f32, f32)> {
        let (x, y) = at?;
        let l = self.layer.as_ref()?;
        Some((x as f32 - (self.width as f32 - l.w) / 2.0, y as f32))
    }

    pub fn hit(&self, at: Option<(f64, f64)>) -> Option<usize> {
        let (x, y) = self.to_layer(at)?;
        self.layer.as_ref()?.hit(x, y)
    }

    fn set_cursor(&mut self, shape: Shape) {
        if self.shape != Some(shape)
            && let Some((_, Some(device))) = &self.pointer
        {
            device.set_shape(self.serial, shape);
            self.shape = Some(shape);
        }
    }

    /// Adopte un nouveau calque : fondu si le contenu change de nature, remplacement sinon.
    fn adopt(&mut self, layer: Layer, transition: Transition) {
        let (w, h) = (layer.pixmap.width() as f32, layer.pixmap.height() as f32);
        let r = layer.radius * self.scale;
        let old = self.layer.take();
        let m = &mut self.motion;
        if transition != Transition::None
            && let Some(old) = old
        {
            if transition == Transition::Full {
                m.w.to(w);
                m.h.to(h);
                m.r.to(r);
                m.pace = if h < m.h.value - 1.0 { 0.75 } else { 1.0 };
            } else {
                m.w.snap(w);
                m.h.snap(h);
                m.r.snap(r);
                m.pace = 0.5;
            }
            if old.key != layer.key {
                self.previous = Some(old);
                m.fade = 0.0;
            }
            if !self.animating {
                m.last = None;
            }
            self.animating = true;
        } else {
            m.w.snap(w);
            m.h.snap(h);
            m.r.snap(r);
            m.fade = 1.0;
            self.previous = None;
            self.animating = false;
        }
        // Les clics visent tout de suite la forme d'arrivée.
        if let Ok(region) = Region::new(&self.compositor) {
            region.add(((self.width as f32 - layer.w) / 2.0).floor() as i32, 0, layer.w.ceil() as i32, layer.h.ceil() as i32);
            self.window.wl_surface().set_input_region(Some(region.wl_region()));
        }
        self.layer = Some(layer);
    }

    fn paint(&mut self, theme: &Theme, duration: f32) -> Result<()> {
        let started = Instant::now();
        if self.animating {
            // Première image : un pas d'une image, pas le temps écoulé depuis le repos.
            let dt = self.motion.last.map_or(1.0 / 60.0, |t| started.duration_since(t).as_secs_f32()).min(0.1);
            self.motion.last = Some(started);
            let m = &mut self.motion;
            let duration = duration * m.pace;
            m.fade = (m.fade + dt / duration).min(1.0);
            let moving = [m.w.step(dt, duration, 0.4), m.h.step(dt, duration, 0.4), m.r.step(dt, duration, 0.4)];
            self.animating = moving.contains(&true) || m.fade < 1.0;
            if !self.animating {
                self.previous = None;
            }
        }
        let (bw, bh) = ((self.width as f32 * self.scale).round() as i32, (MAX_HEIGHT * self.scale).round() as i32);
        let rgba = self.shm.formats().contains(&wl_shm::Format::Abgr8888);
        let format = if rgba { wl_shm::Format::Abgr8888 } else { wl_shm::Format::Argb8888 };

        let free = self.buffers.iter().position(|b| b.canvas(&mut self.pool).is_some());
        let index = match free {
            Some(i) => i,
            None => {
                let (buffer, _) = self.pool.create_buffer(bw, bh, bw * 4, format)?;
                self.buffers.push(buffer);
                self.buffers.len() - 1
            }
        };
        let canvas = self.buffers[index].canvas(&mut self.pool).context("tampon occupé")?;
        canvas.fill(0);

        let m = &self.motion;
        let (w, h) = (m.w.value.round(), m.h.value.round());
        let ear = (EAR * self.scale).min(h);
        let x = ((bw as f32 - w) / 2.0).round();
        // L'ancien contenu s'efface vite, le nouveau arrive quand la place est faite.
        let mut sheets = Vec::with_capacity(2);
        if let Some(old) = &self.previous {
            sheets.push(Sheet { pixmap: &old.pixmap, opacity: 1.0 - (m.fade / 0.35).min(1.0) });
        }
        if let Some(new) = &self.layer {
            sheets.push(Sheet { pixmap: &new.pixmap, opacity: ((m.fade - 0.25) / 0.6).clamp(0.0, 1.0) });
        }
        compose(canvas, bw as usize, Shell { x, w, h, radius: m.r.value, ear }, theme.body, &sheets);
        if !rgba {
            for p in canvas.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
            }
        }

        let surface = self.window.wl_surface();
        let now = [(x - ear).floor() as i32, 0, (x + w + ear).ceil() as i32, h.ceil() as i32];
        let old = std::mem::replace(&mut self.painted, now);
        let (x0, x1, y1) = (now[0].min(old[0]), now[2].max(old[2]), now[3].max(old[3]));
        self.buffers[index].attach_to(surface)?;
        surface.damage_buffer(x0, 0, x1 - x0, y1);
        self.viewport.set_destination(self.width as i32, MAX_HEIGHT as i32);
        if self.animating {
            surface.frame(&self.qh, FrameCallbackData(surface.clone()));
            self.frame_pending = true;
        }
        self.window.commit();
        // Une animation peut demander un troisième tampon ; il ne sert plus au repos.
        if !self.animating {
            self.buffers.truncate(2);
        }
        self.record(started);
        Ok(())
    }

    fn record(&mut self, started: Instant) {
        if self.stats.is_some() && !self.shown {
            self.shown = true;
            eprintln!("nacre-stats premiere_image_us={}", self.born.elapsed().as_micros());
        }
        let done = !self.animating;
        if let Some(s) = &mut self.stats {
            s.push(started.elapsed().as_micros() as u32);
            if done {
                s.sort_unstable();
                eprintln!("nacre-stats images={} mediane_us={} p95_us={} max_us={}", s.len(), s[s.len() / 2], s[s.len() * 95 / 100], s[s.len() - 1]);
                s.clear();
            }
        }
    }
}

impl App {
    /// Repeint le calque si l'état a changé, puis la surface si le compositeur est prêt.
    pub fn draw(&mut self) {
        if !self.surface.configured || !self.visible {
            return;
        }
        let transition = match (self.cfg.animation.enabled && !self.instant, self.system_animations) {
            (false, _) => Transition::None,
            (true, false) => Transition::Fade,
            (true, true) => Transition::Full,
        };
        let mut redraw = self.surface.animating;
        if self.dirty {
            self.dirty = false;
            self.instant = false;
            let mut hover = self.surface.hit(self.pointer);
            // La disposition peut changer sous le pointeur : une seconde passe corrige le survol.
            for _ in 0..2 {
                let scene = Scene {
                    state: &self.state,
                    cfg: &self.cfg,
                    theme: Theme::get(self.cfg.theme.name),
                    scale: self.surface.scale,
                    bar: self.bar,
                    hover,
                    pressed: self.pressed,
                    now: Local::now(),
                    instant: Instant::now(),
                };
                let started = Instant::now();
                let layer = view::build(&mut self.assets, &scene);
                if self.surface.stats.is_some() {
                    eprintln!("nacre-stats calque_us={} largeur={} hauteur={}", started.elapsed().as_micros(), layer.w, layer.h);
                }
                self.surface.adopt(layer, transition);
                let actual = self.surface.hit(self.pointer);
                if actual == hover {
                    break;
                }
                hover = actual;
            }
            self.set_hover_cursor(hover);
            self.hover = hover;
            redraw = true;
        }
        if !redraw {
            return;
        }
        if self.surface.frame_pending {
            // Le compositeur rappellera ; l'image prendra alors le dernier calque.
            self.surface.animating = true;
            return;
        }
        let duration = self.cfg.animation.duration_ms as f32 / 1000.0;
        if let Err(e) = self.surface.paint(&Theme::get(self.cfg.theme.name), duration) {
            self.exit = Some(Err(format!("dessin impossible : {e:#}")));
        }
    }

    fn set_hover_cursor(&mut self, hover: Option<usize>) {
        if self.pointer.is_some() {
            self.surface.set_cursor(if hover.is_some() { Shape::Pointer } else { Shape::Default });
        }
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: u32) {
        // Le dessin a lieu dans `settle`, juste après.
        self.surface.frame_pending = false;
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &wl_output::WlOutput) {}
}

impl WindowHandler for App {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.exit = Some(Ok(()));
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window, _: WindowConfigure, _: u32) {
        // La taille est la nôtre : seul le premier `configure` compte.
        if !self.surface.configured {
            self.surface.configured = true;
            self.dirty = true;
        }
    }
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlPointer, events: &[PointerEvent]) {
        for e in events {
            match e.kind {
                PointerEventKind::Enter { serial } => {
                    self.surface.serial = serial;
                    self.surface.shape = None;
                    self.pointer_moved(Some(e.position));
                }
                PointerEventKind::Motion { .. } => self.pointer_moved(Some(e.position)),
                PointerEventKind::Leave { .. } => self.pointer_moved(None),
                PointerEventKind::Press { button: BTN_LEFT, .. } => self.pressed(),
                PointerEventKind::Release { button: BTN_LEFT, .. } => self.released(),
                PointerEventKind::Press { button: BTN_MIDDLE, .. } => self.click(self.cfg.behavior.middle_click),
                PointerEventKind::Axis { vertical, .. } => {
                    // Molette : 120 par cran. Pavé tactile : 15 points valent un cran.
                    let steps = if vertical.value120 != 0 { f64::from(vertical.value120) / 120.0 } else { vertical.absolute / 15.0 };
                    self.scrolled(steps);
                }
                _ => {}
            }
        }
        let hover = self.surface.hit(self.pointer);
        self.set_hover_cursor(hover);
        // Repeindre seulement si la cible survolée change, pas à chaque mouvement.
        self.dirty |= hover != self.hover;
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.surface.seats
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: WlSeat, c: Capability) {
        if c == Capability::Pointer
            && self.surface.pointer.is_none()
            && let Ok(pointer) = self.surface.seats.get_pointer(qh, &seat)
        {
            let shape = self.surface.cursor.as_ref().map(|m| m.get_shape_device(&pointer, qh));
            self.surface.pointer = Some((pointer, shape));
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat, c: Capability) {
        if c == Capability::Pointer
            && let Some((pointer, shape)) = self.surface.pointer.take()
        {
            if let Some(s) = shape {
                s.destroy();
            }
            pointer.release();
            self.pointer_moved(None);
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.surface.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.surface.shm
    }
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.surface.registry
    }
    registry_handlers![OutputState, SeatState];
}

delegate_registry!(App);
delegate_dispatch2!(App);
