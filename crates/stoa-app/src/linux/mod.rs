mod keymap;
mod shm;

use std::{
    fs::File,
    os::{
        fd::{AsFd, AsRawFd, BorrowedFd},
        unix::fs::FileExt,
    },
    sync::Arc,
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::{Errno, read, write},
    pipe::{PipeFlags, pipe_with},
};
use stoa_core::ThemeMode;
use stoa_ui::{HEADER, HEIGHT, MIN_HEIGHT, MIN_WIDTH, Target, WIDTH};
use wayrs_client::{
    Connection, EventCtx, IoMode,
    protocol::{
        WlCompositor, WlKeyboard, WlPointer, WlSeat, WlShm, WlSurface, wl_keyboard, wl_pointer,
        wl_seat,
    },
};
use wayrs_protocols::{
    cursor_shape_v1::{WpCursorShapeDeviceV1, WpCursorShapeManagerV1, wp_cursor_shape_device_v1},
    fractional_scale_v1::{WpFractionalScaleManagerV1, wp_fractional_scale_v1},
    viewporter::{WpViewport, WpViewporter},
    xdg_decoration_unstable_v1::{
        ZxdgDecorationManagerV1, ZxdgToplevelDecorationV1, zxdg_toplevel_decoration_v1,
    },
    xdg_shell::{XdgSurface, XdgToplevel, XdgWmBase, xdg_surface, xdg_toplevel, xdg_wm_base},
};

use crate::app::App;
use keymap::Keymap;
use shm::Buffers;

const TICK: Duration = Duration::from_secs(30);
const LEFT_BUTTON: u32 = 0x110;
const SHIFT: u32 = 1;
const CONTROL: u32 = 4;
const ALT_OR_SUPER: u32 = 8 | 64;
const WHEEL_STEP: f32 = 4.0;

struct Window {
    app: App,
    shm: WlShm,
    surface: WlSurface,
    toplevel: XdgToplevel,
    viewport: Option<WpViewport>,
    cursors: Option<WpCursorShapeManagerV1>,
    cursor: Option<WpCursorShapeDeviceV1>,
    seat: Option<WlSeat>,
    pointer: Option<WlPointer>,
    keyboard: Option<WlKeyboard>,
    buffers: Buffers,
    size: (u32, u32),
    scale_120: u32,
    at: (f32, f32),
    is_wheel: bool,
    keymap: Keymap,
    layout: u32,
    modifiers: u32,
    is_configured: bool,
    is_dirty: bool,
    is_closed: bool,
}

pub fn report(_: &str) {}

pub fn run(theme: ThemeMode, updated: Option<&str>) -> Result<(), String> {
    let (woken, waker) =
        pipe_with(PipeFlags::CLOEXEC | PipeFlags::NONBLOCK).map_err(|e| format!("pipe: {e}"))?;
    let app = App::start(
        theme,
        updated,
        Arc::new(move || {
            let _ = write(&waker, &[1]);
        }),
    )?;
    let (mut conn, mut window) = open(app)?;
    window.app.wait_for_apps();

    let mut next_tick = Instant::now() + TICK;
    while !window.is_closed && !window.app.is_closing() {
        if window.is_dirty && window.is_configured && window.buffers.is_ready() {
            window.draw(&mut conn)?;
        }
        conn.flush(IoMode::Blocking)
            .map_err(|e| format!("lost the desktop: {e}"))?;

        // SAFETY: `conn` stays open for the whole loop.
        let wayland = unsafe { BorrowedFd::borrow_raw(conn.as_raw_fd()) };
        let mut sources = [
            PollFd::new(&wayland, PollFlags::IN),
            PollFd::new(&woken, PollFlags::IN),
        ];
        let wait = next_tick.saturating_duration_since(Instant::now());
        let wait = Timespec::try_from(wait).ok();
        match poll(&mut sources, wait.as_ref()) {
            Ok(_) | Err(Errno::INTR) => {}
            Err(e) => return Err(format!("poll: {e}")),
        }
        let [has_events, was_woken] = sources.map(|s| !s.revents().is_empty());
        if was_woken {
            let _ = read(woken.as_fd(), &mut [0; 64]);
            window.is_dirty |= window.app.deliver();
        }
        if has_events {
            match conn.recv_events(IoMode::NonBlocking) {
                Ok(()) => conn.dispatch_events(&mut window),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(format!("lost the desktop: {e}")),
            }
        }
        if Instant::now() >= next_tick {
            window.is_dirty |= window.app.tick();
            next_tick = Instant::now() + TICK;
        }
    }
    let Window { app, .. } = window;
    drop(conn);
    app.finish()
}

fn open(app: App) -> Result<(Connection<Window>, Window), String> {
    let mut conn = Connection::<Window>::connect()
        .map_err(|e| format!("couldn't open a window, because there is no Wayland desktop: {e}"))?;
    conn.blocking_roundtrip()
        .map_err(|e| format!("couldn't talk to the desktop: {e}"))?;
    let missing = |what: &str| format!("this desktop has no {what}");
    let compositor: WlCompositor = conn
        .bind_singleton(4..=6)
        .map_err(|_| missing("wl_compositor"))?;
    let shm: WlShm = conn.bind_singleton(1..=1).map_err(|_| missing("wl_shm"))?;
    let shell: XdgWmBase = conn
        .bind_singleton_with_cb(1..=6, |ctx: EventCtx<Window, XdgWmBase>| {
            if let xdg_wm_base::Event::Ping(serial) = ctx.event {
                ctx.proxy.pong(ctx.conn, serial);
            }
        })
        .map_err(|_| missing("xdg_wm_base"))?;
    let seat: Option<WlSeat> = conn.bind_singleton_with_cb(5..=8, on_seat).ok();
    let viewporter: Option<WpViewporter> = conn.bind_singleton(1..=1).ok();
    let scales: Option<WpFractionalScaleManagerV1> = conn.bind_singleton(1..=1).ok();
    let decorations: Option<ZxdgDecorationManagerV1> = conn.bind_singleton(1..=1).ok();
    let cursors = conn.bind_singleton(1..=1).ok();

    let surface = compositor.create_surface(&mut conn);
    let viewport = viewporter.map(|v| v.get_viewport(&mut conn, surface));
    if let Some(scales) = scales.filter(|_| viewport.is_some()) {
        scales.get_fractional_scale_with_cb(&mut conn, surface, |ctx| {
            let wp_fractional_scale_v1::Event::PreferredScale(scale) = ctx.event else {
                return;
            };
            let window: &mut Window = ctx.state;
            window.is_dirty |= window.scale_120 != scale;
            window.scale_120 = scale.max(120);
        });
    }
    let toplevel = shell
        .get_xdg_surface_with_cb(&mut conn, surface, |ctx: EventCtx<Window, XdgSurface>| {
            if let xdg_surface::Event::Configure(serial) = ctx.event {
                ctx.proxy.ack_configure(ctx.conn, serial);
                ctx.state.is_configured = true;
                ctx.state.is_dirty = true;
            }
        })
        .get_toplevel_with_cb(&mut conn, |ctx: EventCtx<Window, XdgToplevel>| {
            match ctx.event {
                xdg_toplevel::Event::Configure(wanted) => {
                    let (w, h) = (wanted.width.max(0) as u32, wanted.height.max(0) as u32);
                    let size = &mut ctx.state.size;
                    size.0 = if w > 0 { w } else { size.0 };
                    size.1 = if h > 0 { h } else { size.1 };
                }
                xdg_toplevel::Event::Close => ctx.state.is_closed = true,
                _ => {}
            }
        });
    toplevel.set_title(&mut conn, c"Stoa Hub".into());
    toplevel.set_app_id(&mut conn, c"stoa".into());
    toplevel.set_min_size(&mut conn, MIN_WIDTH as i32, MIN_HEIGHT as i32);

    let mut window = Window {
        app,
        shm,
        surface,
        toplevel,
        viewport,
        cursors,
        cursor: None,
        seat,
        pointer: None,
        keyboard: None,
        buffers: Buffers::default(),
        size: (WIDTH, HEIGHT),
        scale_120: 120,
        at: (0.0, 0.0),
        is_wheel: false,
        keymap: Keymap::default(),
        layout: 0,
        modifiers: 0,
        is_configured: false,
        is_dirty: true,
        is_closed: false,
    };
    window.app.ui.has_close_button = decorations.is_none();
    if let Some(decorations) = decorations {
        decorations
            .get_toplevel_decoration_with_cb(
                &mut conn,
                toplevel,
                |ctx: EventCtx<Window, ZxdgToplevelDecorationV1>| {
                    if let zxdg_toplevel_decoration_v1::Event::Configure(mode) = ctx.event {
                        ctx.state.app.ui.has_close_button =
                            mode == zxdg_toplevel_decoration_v1::Mode::ClientSide;
                    }
                },
            )
            .set_mode(&mut conn, zxdg_toplevel_decoration_v1::Mode::ServerSide);
    }
    surface.commit(&mut conn);
    Ok((conn, window))
}

impl Window {
    fn draw(&mut self, conn: &mut Connection<Self>) -> Result<(), String> {
        let scale = self.scale_120 as f32 / 120.0;
        let side = |length: u32| (length as f32 * scale).round().max(1.0) as u32;
        let size = (side(self.size.0), side(self.size.1));
        let (buffer, pixels) = self.buffers.next(conn, self.shm, size, |window, index| {
            window.buffers.release(index);
        })?;
        self.app.paint_bgra(Target {
            pixels,
            width: size.0,
            height: size.1,
            scale,
        });
        if let Some(viewport) = self.viewport {
            viewport.set_destination(conn, self.size.0 as i32, self.size.1 as i32);
        }
        self.surface.attach(conn, Some(buffer), 0, 0);
        self.surface
            .damage_buffer(conn, 0, 0, size.0 as i32, size.1 as i32);
        self.surface.commit(conn);
        self.is_dirty = false;
        Ok(())
    }
}

fn on_seat(ctx: EventCtx<Window, WlSeat>) {
    let wl_seat::Event::Capabilities(has) = ctx.event else {
        return;
    };
    let window = ctx.state;
    if !has.contains(wl_seat::Capability::Pointer) {
        if let Some(cursor) = window.cursor.take() {
            cursor.destroy(ctx.conn);
        }
        if let Some(pointer) = window.pointer.take() {
            pointer.release(ctx.conn);
            window.is_dirty |= window.app.ui.pointer_leave();
        }
    } else if window.pointer.is_none() {
        let pointer = ctx.proxy.get_pointer_with_cb(ctx.conn, on_pointer);
        window.cursor = window.cursors.map(|c| c.get_pointer(ctx.conn, pointer));
        window.pointer = Some(pointer);
    }
    if !has.contains(wl_seat::Capability::Keyboard) {
        if let Some(keyboard) = window.keyboard.take() {
            keyboard.release(ctx.conn);
        }
    } else if window.keyboard.is_none() {
        window.keyboard = Some(ctx.proxy.get_keyboard_with_cb(ctx.conn, on_key));
    }
}

fn on_pointer(ctx: EventCtx<Window, WlPointer>) {
    let window = ctx.state;
    match ctx.event {
        wl_pointer::Event::Enter(enter) => {
            if let Some(cursor) = window.cursor {
                let arrow = wp_cursor_shape_device_v1::Shape::Default;
                cursor.set_shape(ctx.conn, enter.serial, arrow);
            }
            window.at = (enter.surface_x.as_f32(), enter.surface_y.as_f32());
            window.is_dirty |= window.app.ui.pointer_move(window.at.0, window.at.1);
        }
        wl_pointer::Event::Motion(motion) => {
            window.at = (motion.surface_x.as_f32(), motion.surface_y.as_f32());
            window.is_dirty |= window.app.ui.pointer_move(window.at.0, window.at.1);
        }
        wl_pointer::Event::Leave(_) => window.is_dirty |= window.app.ui.pointer_leave(),
        wl_pointer::Event::Button(button) if button.button == LEFT_BUTTON => {
            let (x, y) = window.at;
            if button.state == wl_pointer::ButtonState::Pressed {
                window.app.ui.press(x, y);
                let on_header = y < HEADER && window.app.ui.pressed.is_none();
                if let Some(seat) = window.seat.filter(|_| on_header) {
                    window.toplevel.r#move(ctx.conn, seat, button.serial);
                }
            } else {
                window.app.release(x, y);
            }
            window.is_dirty = true;
        }
        wl_pointer::Event::AxisSource(source) => {
            window.is_wheel = source == wl_pointer::AxisSource::Wheel;
        }
        wl_pointer::Event::Axis(axis) if axis.axis == wl_pointer::Axis::VerticalScroll => {
            let step = if window.is_wheel { WHEEL_STEP } else { 1.0 };
            if window.app.ui.wheel(axis.value.as_f32() * step) {
                window.is_dirty = true;
            }
        }
        _ => {}
    }
}

fn on_key(ctx: EventCtx<Window, WlKeyboard>) {
    let window = ctx.state;
    match ctx.event {
        wl_keyboard::Event::Keymap(keymap) => {
            window.keymap = read_keymap(keymap).unwrap_or_default();
        }
        wl_keyboard::Event::Modifiers(modifiers) => {
            window.modifiers = modifiers.mods_depressed;
            window.layout = modifiers.group;
        }
        wl_keyboard::Event::Key(key) if key.state == wl_keyboard::KeyState::Pressed => {
            let held = |modifier| window.modifiers & modifier != 0;
            let (shift, control) = (held(SHIFT), held(CONTROL));
            let named = window.keymap.key(key.key, window.layout, shift, control);
            if let Some(key) = named.filter(|_| !held(ALT_OR_SUPER)) {
                window.app.key(key);
                window.is_dirty = true;
            }
        }
        _ => {}
    }
}

fn read_keymap(keymap: wl_keyboard::KeymapArgs) -> Option<Keymap> {
    let mut text = vec![0; keymap.size as usize];
    File::from(keymap.fd).read_exact_at(&mut text, 0).ok()?;
    Some(Keymap::parse(&String::from_utf8_lossy(&text)))
}
