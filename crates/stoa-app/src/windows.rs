use std::{
    mem,
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicIsize, Ordering},
    },
};

use stoa_core::{Palette, ThemeMode};
use stoa_ui::{HEIGHT, Key, MIN_HEIGHT, MIN_WIDTH, Target, WIDTH};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
                DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
            },
            Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, DIB_RGB_COLORS, EndPaint,
                GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO,
                MonitorFromWindow, PAINTSTRUCT, SetDIBitsToDevice,
            },
        },
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow},
            Input::KeyboardAndMouse::{
                GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT,
                TrackMouseEvent, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_HOME, VK_LEFT,
                VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
            },
            WindowsAndMessaging::{
                CREATESTRUCTW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow,
                DispatchMessageW, FindWindowW, GWLP_USERDATA, GetClientRect, GetMessageW,
                GetWindowLongPtrW, GetWindowRect, IDC_ARROW, IsIconic, LoadCursorW, LoadIconW,
                MB_ICONERROR, MINMAXINFO, MSG, MessageBoxW, PostMessageW, PostQuitMessage,
                RegisterClassW, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER,
                SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
                TranslateMessage, WM_APP, WM_CHAR, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
                WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
                WM_MOUSEWHEEL, WM_NCCREATE, WM_PAINT, WM_SETTINGCHANGE, WM_SIZE, WM_TIMER,
                WNDCLASSW, WS_OVERLAPPEDWINDOW,
            },
        },
    },
    core::{PCWSTR, w},
};

use crate::{app::App, theme};

const WINDOW_CLASS: PCWSTR = w!("StoaHubWindow");
const WM_WAKE: u32 = WM_APP + 1;
const TICK_MS: u32 = 30_000;
const WHEEL_STEP: f32 = 60.0;
const HANDLED: [u32; 15] = [
    WM_PAINT,
    WM_SIZE,
    WM_GETMINMAXINFO,
    WM_DPICHANGED,
    WM_SETTINGCHANGE,
    WM_WAKE,
    WM_TIMER,
    WM_MOUSEMOVE,
    WM_MOUSELEAVE,
    WM_LBUTTONDOWN,
    WM_LBUTTONUP,
    WM_MOUSEWHEEL,
    WM_KEYDOWN,
    WM_CHAR,
    WM_DESTROY,
];

struct Window {
    handle: HWND,
    app: App,
    pixels: Vec<u8>,
    dpi: u32,
    is_tracking: bool,
}

pub fn report(why: &str) {
    let why: Vec<u16> = why.encode_utf16().chain([0]).collect();
    // SAFETY: both strings end with a zero and outlive the call.
    unsafe { MessageBoxW(null_mut(), why.as_ptr(), w!("Stoa Hub"), MB_ICONERROR) };
}

pub fn run(mode: ThemeMode, updated: Option<&str>) -> Result<(), String> {
    if !is_only_one() {
        return Ok(());
    }
    let wake_handle = Arc::new(AtomicIsize::new(0));
    let wake = {
        let handle = Arc::clone(&wake_handle);
        Arc::new(move || {
            let handle = handle.load(Ordering::Acquire) as HWND;
            if !handle.is_null() {
                // SAFETY: posting to a window that is gone only fails.
                unsafe { PostMessageW(handle, WM_WAKE, 0, 0) };
            }
        })
    };
    let app = App::start(mode, updated, wake)?;
    let window = Box::into_raw(Box::new(Window {
        handle: null_mut(),
        app,
        pixels: Vec::new(),
        dpi: 96,
        is_tracking: false,
    }));
    // SAFETY: `window` stays allocated until the message loop ends, and only this thread uses it.
    unsafe {
        let handle = create(window)?;
        wake_handle.store(handle as isize, Ordering::Release);
        (*window).dpi = GetDpiForWindow(handle).max(96);
        (*window).color_title_bar();
        fit_on_screen(handle);
        (*window).app.wait_for_apps();
        PostMessageW(handle, WM_WAKE, 0, 0);
        SetTimer(handle, 1, TICK_MS, None);
        ShowWindow(handle, SW_SHOW);
        let mut message = MSG::default();
        while GetMessageW(&raw mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&raw const message);
            DispatchMessageW(&raw const message);
        }
        wake_handle.store(0, Ordering::Release);
        Box::from_raw(window).app.finish()
    }
}

fn is_only_one() -> bool {
    // SAFETY: plain calls with constant strings. Windows closes the mutex when the process ends.
    unsafe {
        let mutex = CreateMutexW(null(), 0, w!("Local\\StoaHub"));
        if mutex.is_null() || GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        let other = FindWindowW(WINDOW_CLASS, null());
        if other.is_null() {
            return true;
        }
        if IsIconic(other) != 0 {
            ShowWindow(other, SW_RESTORE);
        }
        SetForegroundWindow(other);
        false
    }
}

unsafe fn create(window: *mut Window) -> Result<HWND, String> {
    // SAFETY: the class and the window name are constants, and `window` outlives the window.
    unsafe {
        let module = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: module,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: LoadIconW(module, std::ptr::without_provenance(1)),
            lpszClassName: WINDOW_CLASS,
            ..mem::zeroed()
        };
        RegisterClassW(&raw const class);
        let (width, height) = outer_size(WIDTH, HEIGHT, GetDpiForSystem());
        let handle = CreateWindowExW(
            0,
            WINDOW_CLASS,
            w!("Stoa Hub"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            width,
            height,
            null_mut(),
            null_mut(),
            module,
            window.cast(),
        );
        if handle.is_null() {
            return Err(format!(
                "Windows couldn't open the window (error {}).",
                GetLastError()
            ));
        }
        Ok(handle)
    }
}

/// Keeps a new window out from under the taskbar of a small screen.
fn fit_on_screen(handle: HWND) {
    let mut window = RECT::default();
    let mut monitor = MONITORINFO {
        cbSize: mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: both structures are valid for the calls, and `cbSize` is the size of the second.
    unsafe {
        let screen = MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST);
        if GetWindowRect(handle, &raw mut window) == 0
            || GetMonitorInfoW(screen, &raw mut monitor) == 0
        {
            return;
        }
        let free = monitor.rcWork;
        let width = (window.right - window.left).min(free.right - free.left);
        let height = (window.bottom - window.top).min(free.bottom - free.top);
        let x = window.left.min(free.right - width).max(free.left);
        let y = window.top.min(free.bottom - height).max(free.top);
        let flags = SWP_NOACTIVATE | SWP_NOZORDER;
        SetWindowPos(handle, null_mut(), x, y, width, height, flags);
    }
}

fn outer_size(width: u32, height: u32, dpi: u32) -> (i32, i32) {
    let side = |length: u32| (length * dpi / 96) as i32;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: side(width),
        bottom: side(height),
    };
    // SAFETY: `rect` is valid for the call.
    unsafe { AdjustWindowRectExForDpi(&raw mut rect, WS_OVERLAPPEDWINDOW, 0, 0, dpi) };
    (rect.right - rect.left, rect.bottom - rect.top)
}

impl Window {
    fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    fn point(&self, lparam: LPARAM) -> (f32, f32) {
        let (x, y) = (lparam as i16, (lparam >> 16) as i16);
        (f32::from(x) / self.scale(), f32::from(y) / self.scale())
    }

    fn repaint(&self) {
        // SAFETY: a null area means the whole window.
        unsafe { InvalidateRect(self.handle, null(), 0) };
    }

    fn repaint_if(&self, changed: bool) {
        if changed {
            self.repaint();
        }
    }

    fn color_title_bar(&self) {
        let pal = Palette::of(self.app.ui.theme);
        let is_dark = u32::from(self.app.ui.theme == ThemeMode::Dark);
        for (what, value) in [
            (DWMWA_USE_IMMERSIVE_DARK_MODE, is_dark),
            (DWMWA_CAPTION_COLOR, pal.panel.to_colorref()),
            (DWMWA_BORDER_COLOR, pal.line.to_colorref()),
            (DWMWA_TEXT_COLOR, pal.text.to_colorref()),
        ] {
            // SAFETY: every one of these attributes takes four bytes.
            unsafe {
                DwmSetWindowAttribute(self.handle, what as u32, (&raw const value).cast(), 4);
            }
        }
    }

    fn paint(&mut self) {
        let mut area = RECT::default();
        // SAFETY: `area` is valid for the call.
        unsafe { GetClientRect(self.handle, &raw mut area) };
        let (width, height) = (area.right as u32, area.bottom as u32);
        self.pixels.resize(width as usize * height as usize * 4, 0);
        let scale = self.scale();
        if width > 0 && height > 0 {
            self.app.paint_bgra(Target {
                pixels: &mut self.pixels,
                width,
                height,
                scale,
            });
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..BITMAPINFOHEADER::default()
            },
            ..BITMAPINFO::default()
        };
        // SAFETY: `pixels` holds `height` rows of `width` four-byte pixels, as `info` says.
        unsafe {
            let mut paint = mem::zeroed::<PAINTSTRUCT>();
            let screen = BeginPaint(self.handle, &raw mut paint);
            SetDIBitsToDevice(
                screen,
                0,
                0,
                width,
                height,
                0,
                0,
                0,
                height,
                self.pixels.as_ptr().cast(),
                &raw const info,
                DIB_RGB_COLORS,
            );
            EndPaint(self.handle, &raw const paint);
        }
    }

    fn watch_for_leave(&mut self) {
        if self.is_tracking {
            return;
        }
        let mut track = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.handle,
            dwHoverTime: 0,
        };
        // SAFETY: `track` is valid for the call.
        self.is_tracking = unsafe { TrackMouseEvent(&raw mut track) } != 0;
    }
}

unsafe extern "system" fn on_message(
    handle: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Windows passes valid arguments for each message, and the pointer set in
    // `WM_NCCREATE` stays valid until the message loop has ended.
    unsafe {
        if message == WM_NCCREATE {
            let window = (*(lparam as *const CREATESTRUCTW)).lpCreateParams as *mut Window;
            (*window).handle = handle;
            SetWindowLongPtrW(handle, GWLP_USERDATA, window as isize);
        }
        if message == WM_ERASEBKGND {
            return 1;
        }
        let window = GetWindowLongPtrW(handle, GWLP_USERDATA) as *mut Window;
        if window.is_null()
            || !HANDLED.contains(&message)
            || !handle_message(window, message, wparam, lparam)
        {
            return DefWindowProcW(handle, message, wparam, lparam);
        }
        if (*window).app.is_closing() {
            DestroyWindow(handle);
        }
        0
    }
}

unsafe fn handle_message(
    window: *mut Window,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> bool {
    // SAFETY: see `on_message`. Calls that send messages back here come after the last use of `me`.
    let me = unsafe { &mut *window };
    match message {
        WM_PAINT => me.paint(),
        WM_SIZE => me.repaint(),
        WM_GETMINMAXINFO => {
            let (x, y) = outer_size(MIN_WIDTH, MIN_HEIGHT, me.dpi);
            // SAFETY: `lparam` points to this structure for this message.
            let limits = unsafe { &mut *(lparam as *mut MINMAXINFO) };
            (limits.ptMinTrackSize.x, limits.ptMinTrackSize.y) = (x, y);
        }
        WM_DPICHANGED => {
            me.dpi = (wparam & 0xFFFF) as u32;
            let handle = me.handle;
            // SAFETY: `lparam` points to the suggested place for this message.
            unsafe {
                let to = *(lparam as *const RECT);
                let (w, h) = (to.right - to.left, to.bottom - to.top);
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                SetWindowPos(handle, null_mut(), to.left, to.top, w, h, flags);
            }
        }
        WM_SETTINGCHANGE => {
            me.app.ui.theme = theme::detect();
            me.color_title_bar();
            me.repaint();
        }
        WM_WAKE => {
            let changed = me.app.deliver();
            me.repaint_if(changed);
        }
        WM_TIMER => {
            let changed = me.app.tick();
            me.repaint_if(changed);
        }
        WM_MOUSEMOVE => {
            me.watch_for_leave();
            let (x, y) = me.point(lparam);
            let changed = me.app.ui.pointer_move(x, y);
            me.repaint_if(changed);
        }
        WM_MOUSELEAVE => {
            me.is_tracking = false;
            let changed = me.app.ui.pointer_leave();
            me.repaint_if(changed);
        }
        WM_LBUTTONDOWN => {
            let (x, y) = me.point(lparam);
            me.app.ui.press(x, y);
            me.repaint();
            // SAFETY: a plain call with this window's handle.
            unsafe { SetCapture(me.handle) };
        }
        WM_LBUTTONUP => {
            let (x, y) = me.point(lparam);
            me.app.release(x, y);
            me.repaint();
            // SAFETY: a plain call without arguments.
            unsafe { ReleaseCapture() };
        }
        WM_MOUSEWHEEL => {
            let notches = f32::from((wparam >> 16) as i16) / 120.0;
            let changed = me.app.ui.wheel(-notches * WHEEL_STEP);
            me.repaint_if(changed);
        }
        WM_KEYDOWN => {
            let is_repeat = lparam & (1 << 30) != 0;
            let Some(key) = named_key(wparam as u16) else {
                return false;
            };
            if !is_repeat || matches!(key, Key::Up | Key::Down | Key::PageUp | Key::PageDown) {
                me.app.key(key);
                me.repaint();
            }
        }
        WM_CHAR if wparam == '?' as usize => {
            me.app.key(Key::Help);
            me.repaint();
        }
        // SAFETY: a plain call.
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return false,
    }
    true
}

fn named_key(code: u16) -> Option<Key> {
    // SAFETY: a plain call.
    let is_down = |key: u16| unsafe { GetKeyState(i32::from(key)) } < 0;
    let (shift, control) = (is_down(VK_SHIFT), is_down(VK_CONTROL));
    const R: u16 = b'R' as u16;
    const U: u16 = b'U' as u16;
    Some(match code {
        VK_ESCAPE => Key::Escape,
        VK_TAB if shift => Key::BackTab,
        VK_TAB => Key::Tab,
        VK_RETURN => Key::Enter,
        VK_SPACE => Key::Space,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_F1 => Key::Help,
        R if control => Key::Check,
        U if shift => Key::UpdateAll,
        U if !control => Key::Update,
        _ => return None,
    })
}
