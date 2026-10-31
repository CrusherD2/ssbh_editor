//! Color button with the standard picker, a hex field, and a screen eyedropper.
//!
//! Hex values are sRGB, matching the U8 readout in the picker (`c95050`).
//! The eyedropper samples the composited screen, so it works over this window
//! and over other applications.

use egui::{
    Button, Color32, Context, CursorIcon, Id, Popup, PopupCloseBehavior, Rect, Response, Sense,
    Stroke, StrokeKind, TextEdit, Ui, Vec2, vec2,
};

const EYE_ID: &str = "ssbh_screen_eyedropper";
const VK_LBUTTON: i32 = 0x01;
const VK_ESCAPE: i32 = 0x1B;

/// Linear RGB in 0.0–1.0, the space material vectors use.
pub fn color_edit_button_rgb(ui: &mut Ui, rgb: &mut [f32; 3]) -> Response {
    let mut color = Color32::from(egui::Rgba::from_rgb(rgb[0], rgb[1], rgb[2]));
    let response = color_edit_button(ui, &mut color, false);
    if response.changed() {
        let linear = egui::Rgba::from(color);
        rgb[0] = linear.r();
        rgb[1] = linear.g();
        rgb[2] = linear.b();
    }
    response
}

/// sRGB bytes, the space used by the viewport background.
pub fn color_edit_button_srgb(ui: &mut Ui, srgb: &mut [u8; 3]) -> Response {
    let mut color = Color32::from_rgb(srgb[0], srgb[1], srgb[2]);
    let response = color_edit_button(ui, &mut color, false);
    if response.changed() {
        srgb[0] = color.r();
        srgb[1] = color.g();
        srgb[2] = color.b();
    }
    response
}

/// Unmultiplied sRGBA bytes.
pub fn color_edit_button_srgba_unmultiplied(ui: &mut Ui, srgba: &mut [u8; 4]) -> Response {
    let mut color = Color32::from_rgba_unmultiplied(srgba[0], srgba[1], srgba[2], srgba[3]);
    let response = color_edit_button(ui, &mut color, true);
    if response.changed() {
        srgba[0] = color.r();
        srgba[1] = color.g();
        srgba[2] = color.b();
        srgba[3] = color.a();
    }
    response
}

/// Keep the screen eyedropper sampling while the cursor is outside this window.
pub fn tick_screen_eyedropper(ctx: &Context) {
    let Some(mut state) = load_eyedropper(ctx) else {
        return;
    };
    if !state.seen {
        clear_eyedropper(ctx);
        return;
    }
    state.seen = false;
    if let Some(update) = poll_screen_pick() {
        state.preview = update.preview;
        if state.outcome.is_none() {
            state.outcome = update.outcome;
        }
    }
    let popup = state.popup_rect;
    store_eyedropper(ctx, state);
    publish_pick_ignore(ctx, popup);
    ctx.request_repaint();
}

fn color_edit_button(ui: &mut Ui, color: &mut Color32, edit_alpha: bool) -> Response {
    let owner = ui.auto_id_with("eyedropper_owner");
    let mut changed = false;
    match take_eyedropper_outcome(ui.ctx(), owner) {
        Some(EyeOutcome::Picked(rgb)) => {
            let alpha = color.a();
            let picked = Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], alpha);
            if picked != *color {
                *color = picked;
                changed = true;
            }
            clear_eyedropper(ui.ctx());
        }
        Some(EyeOutcome::Cancelled) => clear_eyedropper(ui.ctx()),
        None => {}
    }

    let popup_id = ui.auto_id_with("popup");
    let open = Popup::is_id_open(ui.ctx(), popup_id);
    let mut response = paint_color_button(ui, *color, open);
    response = response.on_hover_text("Click to edit color");

    let eye_active = eyedropper_preview(ui.ctx(), owner).is_some();
    let close = if eye_active {
        PopupCloseBehavior::IgnoreClicks
    } else {
        PopupCloseBehavior::CloseOnClickOutside
    };

    Popup::menu(&response)
        .id(popup_id)
        .close_behavior(close)
        .show(|ui| {
            ui.spacing_mut().slider_width = 275.0;
            let alpha = if edit_alpha {
                egui::color_picker::Alpha::OnlyBlend
            } else {
                egui::color_picker::Alpha::Opaque
            };
            if egui::color_picker::color_picker_color32(ui, color, alpha) {
                changed = true;
            }
            ui.separator();
            if hex_and_eyedropper(ui, color, edit_alpha, owner) {
                changed = true;
            }
            remember_popup_rect(ui.ctx(), owner, ui.min_rect());
        });

    if let Some(preview) = eyedropper_preview(ui.ctx(), owner) {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        show_loupe(ui.ctx(), preview);
    }

    if changed {
        response.mark_changed();
    }
    response
}

fn hex_and_eyedropper(ui: &mut Ui, color: &mut Color32, edit_alpha: bool, owner: Id) -> bool {
    let mut changed = false;
    let preview = eyedropper_preview(ui.ctx(), owner);
    ui.horizontal(|ui| {
        ui.label("Hex");
        let hex_id = ui.id().with("hex_text");
        let display = preview
            .map(|rgb| format_rgb(rgb))
            .unwrap_or_else(|| format_color(*color, edit_alpha));
        let mut text = ui
            .ctx()
            .data(|data| data.get_temp::<String>(hex_id).unwrap_or(display.clone()));
        let editor = ui.add(
            TextEdit::singleline(&mut text)
                .desired_width(88.0)
                .hint_text("c95050"),
        );
        if editor.changed() {
            if let Some(parsed) = parse_hex(&text) {
                let previous = *color;
                apply_hex(color, parsed, edit_alpha);
                changed |= *color != previous;
            }
        }
        if !editor.has_focus() {
            text = if preview.is_some() {
                display
            } else {
                format_color(*color, edit_alpha)
            };
        }
        ui.ctx().data_mut(|data| data.insert_temp(hex_id, text));

        let picking = preview.is_some();
        let button = Button::new(if picking { "Picking" } else { "Pick" });
        let tip = "Eyedropper. Click, then click a pixel in this window or in any other window. Esc cancels.";
        if ui
            .add_enabled(cfg!(windows), button)
            .on_hover_text(tip)
            .on_disabled_hover_text("The screen eyedropper is available on Windows.")
            .clicked()
        {
            if picking {
                clear_eyedropper(ui.ctx());
            } else {
                let current = [color.r(), color.g(), color.b()];
                start_eyedropper(ui.ctx(), owner, current);
            }
        }
    });

    if preview.is_some() {
        ui.label("Click a pixel anywhere on the screen. Right-click or Esc cancels.");
    }
    changed
}

fn paint_color_button(ui: &mut Ui, color: Color32, open: bool) -> Response {
    let size = ui.spacing().interact_size;
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = if open {
            &ui.visuals().widgets.open
        } else {
            ui.style().interact(&response)
        };
        let rect = rect.expand(visuals.expansion);
        let stroke_width = 1.0;
        egui::color_picker::show_color_at(ui.painter(), color, rect.shrink(stroke_width));
        ui.painter().rect_stroke(
            rect,
            visuals.corner_radius.at_most(2),
            Stroke::new(stroke_width, visuals.bg_fill),
            StrokeKind::Inside,
        );
    }
    response
}

fn show_loupe(ctx: &Context, preview: [u8; 3]) {
    let Some(pos) = ctx.pointer_hover_pos() else {
        return;
    };
    egui::Area::new(Id::new("ssbh_eyedropper_loupe"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos + vec2(18.0, 18.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    egui::color_picker::show_color(
                        ui,
                        Color32::from_rgb(preview[0], preview[1], preview[2]),
                        Vec2::splat(24.0),
                    );
                    ui.monospace(format_rgb(preview));
                });
            });
        });
}

#[derive(Clone)]
struct EyeState {
    owner: Id,
    preview: [u8; 3],
    popup_rect: Option<Rect>,
    outcome: Option<EyeOutcome>,
    /// Set when the owning color button is shown, so a closed editor stops sampling.
    seen: bool,
}

#[derive(Clone, Copy)]
enum EyeOutcome {
    Picked([u8; 3]),
    Cancelled,
}

fn start_eyedropper(ctx: &Context, owner: Id, fallback: [u8; 3]) {
    begin_screen_pick(ctx, fallback);
    ctx.data_mut(|data| {
        data.insert_temp(
            Id::new(EYE_ID),
            EyeState {
                owner,
                preview: sample_cursor_rgb().unwrap_or(fallback),
                popup_rect: None,
                outcome: None,
                seen: true,
            },
        );
    });
    ctx.request_repaint();
}

fn load_eyedropper(ctx: &Context) -> Option<EyeState> {
    ctx.data(|data| data.get_temp(Id::new(EYE_ID)))
}

fn store_eyedropper(ctx: &Context, state: EyeState) {
    ctx.data_mut(|data| {
        data.insert_temp(Id::new(EYE_ID), state);
    });
}

fn clear_eyedropper(ctx: &Context) {
    end_screen_pick();
    ctx.data_mut(|data| {
        data.remove::<EyeState>(Id::new(EYE_ID));
    });
}

fn take_eyedropper_outcome(ctx: &Context, owner: Id) -> Option<EyeOutcome> {
    let mut state = load_eyedropper(ctx)?;
    if state.owner != owner {
        return None;
    }
    state.seen = true;
    let outcome = state.outcome.take();
    store_eyedropper(ctx, state);
    outcome
}

fn eyedropper_preview(ctx: &Context, owner: Id) -> Option<[u8; 3]> {
    let state = load_eyedropper(ctx)?;
    if state.owner == owner && state.outcome.is_none() {
        Some(state.preview)
    } else {
        None
    }
}

fn remember_popup_rect(ctx: &Context, owner: Id, rect: Rect) {
    let Some(mut state) = load_eyedropper(ctx) else {
        return;
    };
    if state.owner == owner {
        let popup = rect.expand(6.0);
        state.popup_rect = Some(popup);
        store_eyedropper(ctx, state);
        publish_pick_ignore(ctx, Some(popup));
    }
}

struct ParsedHex {
    rgb: [u8; 3],
    alpha: Option<u8>,
}

fn apply_hex(color: &mut Color32, parsed: ParsedHex, edit_alpha: bool) {
    let alpha = if edit_alpha {
        parsed.alpha.unwrap_or_else(|| color.a())
    } else {
        color.a()
    };
    *color = Color32::from_rgba_unmultiplied(parsed.rgb[0], parsed.rgb[1], parsed.rgb[2], alpha);
}

fn format_color(color: Color32, edit_alpha: bool) -> String {
    if edit_alpha {
        format!(
            "{:02x}{:02x}{:02x}{:02x}",
            color.r(),
            color.g(),
            color.b(),
            color.a()
        )
    } else {
        format_rgb([color.r(), color.g(), color.b()])
    }
}

fn format_rgb(rgb: [u8; 3]) -> String {
    format!("{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

fn parse_hex(text: &str) -> Option<ParsedHex> {
    let text = text.trim().trim_start_matches('#');
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let expanded = match text.len() {
        3 | 4 => text.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 | 8 => text.to_string(),
        _ => return None,
    };
    let digits = expanded.as_str();
    let rgb = [
        u8::from_str_radix(&digits[0..2], 16).ok()?,
        u8::from_str_radix(&digits[2..4], 16).ok()?,
        u8::from_str_radix(&digits[4..6], 16).ok()?,
    ];
    let alpha = if digits.len() == 8 {
        Some(u8::from_str_radix(&digits[6..8], 16).ok()?)
    } else {
        None
    };
    Some(ParsedHex { rgb, alpha })
}

struct PickUpdate {
    preview: [u8; 3],
    outcome: Option<EyeOutcome>,
}

#[derive(Clone, Copy)]
struct PixelRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

fn popup_pixel_rect(ctx: &Context, rect: Rect) -> Option<PixelRect> {
    let pixels_per_point = ctx.pixels_per_point();
    if pixels_per_point <= 0.0 {
        return None;
    }
    let inner = ctx.input(|input| input.viewport().inner_rect)?;
    let screen = rect.translate(inner.min.to_vec2());
    Some(PixelRect {
        left: (screen.left() * pixels_per_point).floor() as i32,
        top: (screen.top() * pixels_per_point).floor() as i32,
        right: (screen.right() * pixels_per_point).ceil() as i32,
        bottom: (screen.bottom() * pixels_per_point).ceil() as i32,
    })
}

fn begin_screen_pick(ctx: &Context, fallback: [u8; 3]) {
    #[cfg(windows)]
    begin_screen_pick_win(ctx, fallback);
    #[cfg(not(windows))]
    {
        let _ = (ctx, fallback);
    }
}

fn end_screen_pick() {
    #[cfg(windows)]
    end_screen_pick_win();
}

fn poll_screen_pick() -> Option<PickUpdate> {
    #[cfg(windows)]
    {
        poll_screen_pick_win()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn publish_pick_ignore(ctx: &Context, popup: Option<Rect>) {
    #[cfg(windows)]
    publish_pick_ignore_win(popup.and_then(|rect| popup_pixel_rect(ctx, rect)));
    #[cfg(not(windows))]
    {
        let _ = (ctx, popup);
    }
}

fn sample_cursor_rgb() -> Option<[u8; 3]> {
    #[cfg(windows)]
    {
        sample_cursor_rgb_win()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn key_down(vk: i32) -> bool {
    #[cfg(windows)]
    {
        unsafe { (GetAsyncKeyState(vk) as u16) & 0x8000 != 0 }
    }
    #[cfg(not(windows))]
    {
        let _ = vk;
        false
    }
}

#[cfg(windows)]
fn sample_cursor_rgb_win() -> Option<[u8; 3]> {
    unsafe {
        let mut point = Point { x: 0, y: 0 };
        if GetCursorPos(&mut point) == 0 {
            return None;
        }
        sample_screen_pixel(point.x, point.y)
    }
}

#[cfg(windows)]
fn sample_screen_pixel(x: i32, y: i32) -> Option<[u8; 3]> {
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let grab = ScreenGrab::new(screen);
        grab.sample(x, y)
    }
}

#[cfg(windows)]
struct ScreenGrab {
    screen: Hdc,
    memory: Hdc,
    bitmap: Hbitmap,
    previous: Hgdiobj,
}

#[cfg(windows)]
impl ScreenGrab {
    fn new(screen: Hdc) -> Self {
        unsafe {
            let memory = CreateCompatibleDC(screen);
            let bitmap = if memory.is_null() {
                std::ptr::null_mut()
            } else {
                CreateCompatibleBitmap(screen, 1, 1)
            };
            let previous = if bitmap.is_null() {
                std::ptr::null_mut()
            } else {
                SelectObject(memory, bitmap as Hgdiobj)
            };
            Self {
                screen,
                memory,
                bitmap,
                previous,
            }
        }
    }

    fn sample(&self, x: i32, y: i32) -> Option<[u8; 3]> {
        unsafe {
            if !self.memory.is_null()
                && !self.bitmap.is_null()
                && BitBlt(
                    self.memory,
                    0,
                    0,
                    1,
                    1,
                    self.screen,
                    x,
                    y,
                    SRCCOPY | CAPTUREBLT,
                ) != 0
            {
                if let Some(rgb) = decode_colorref(GetPixel(self.memory, 0, 0)) {
                    return Some(rgb);
                }
            }
            decode_colorref(GetPixel(self.screen, x, y))
        }
    }
}

#[cfg(windows)]
impl Drop for ScreenGrab {
    fn drop(&mut self) {
        unsafe {
            if !self.previous.is_null() && !self.memory.is_null() {
                SelectObject(self.memory, self.previous);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap as Hgdiobj);
            }
            if !self.memory.is_null() {
                DeleteDC(self.memory);
            }
            if !self.screen.is_null() {
                ReleaseDC(std::ptr::null_mut(), self.screen);
            }
        }
    }
}

#[cfg(windows)]
fn decode_colorref(pixel: u32) -> Option<[u8; 3]> {
    if pixel == 0xFFFF_FFFF {
        None
    } else {
        Some([
            (pixel & 0xFF) as u8,
            ((pixel >> 8) & 0xFF) as u8,
            ((pixel >> 16) & 0xFF) as u8,
        ])
    }
}

#[cfg(windows)]
type Hdc = *mut std::ffi::c_void;
#[cfg(windows)]
type Hbitmap = *mut std::ffi::c_void;
#[cfg(windows)]
type Hgdiobj = *mut std::ffi::c_void;

#[cfg(windows)]
#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[cfg(windows)]
const SRCCOPY: u32 = 0x00CC_0020;
const CAPTUREBLT: u32 = 0x4000_0000;
const WH_MOUSE_LL: i32 = 14;
const WH_KEYBOARD_LL: i32 = 13;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_KEYDOWN: u32 = 0x0100;
const WM_SYSKEYDOWN: u32 = 0x0104;
const HC_ACTION: i32 = 0;

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetDC(hwnd: *mut std::ffi::c_void) -> Hdc;
    fn ReleaseDC(hwnd: *mut std::ffi::c_void, hdc: Hdc) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn GetAsyncKeyState(vkey: i32) -> i16;
    fn SetWindowsHookExW(
        id_hook: i32,
        hook: Option<HookProc>,
        module: *mut std::ffi::c_void,
        thread_id: u32,
    ) -> Hhook;
    fn UnhookWindowsHookEx(hook: Hhook) -> i32;
    fn CallNextHookEx(hook: Hhook, code: i32, wparam: usize, lparam: isize) -> isize;
    fn GetMessageW(msg: *mut Msg, hwnd: *mut std::ffi::c_void, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
}

#[cfg(windows)]
type Hhook = *mut std::ffi::c_void;
#[cfg(windows)]
type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;

#[cfg(windows)]
#[repr(C)]
struct Msg {
    hwnd: *mut std::ffi::c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: Point,
}

#[cfg(windows)]
#[repr(C)]
struct MsllHook {
    pt: Point,
    mouse_data: u32,
    flags: u32,
    time: u32,
    extra: usize,
}

#[cfg(windows)]
#[repr(C)]
struct KbdllHook {
    vk_code: u32,
    scan_code: u32,
    flags: u32,
    time: u32,
    extra: usize,
}

#[cfg(windows)]
struct LivePick {
    active: bool,
    armed: bool,
    preview: [u8; 3],
    outcome: Option<EyeOutcome>,
    ignore: Option<PixelRect>,
    ctx: Context,
}

#[cfg(windows)]
static LIVE_PICK: std::sync::Mutex<Option<LivePick>> = std::sync::Mutex::new(None);
#[cfg(windows)]
static PICK_THREAD_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
fn begin_screen_pick_win(ctx: &Context, fallback: [u8; 3]) {
    ensure_pick_thread();
    let preview = sample_cursor_rgb().unwrap_or(fallback);
    if let Ok(mut live) = LIVE_PICK.lock() {
        *live = Some(LivePick {
            active: true,
            // The Pick button click has already been released.
            armed: !key_down(VK_LBUTTON),
            preview,
            outcome: None,
            ignore: None,
            ctx: ctx.clone(),
        });
    }
}

#[cfg(windows)]
fn end_screen_pick_win() {
    if let Ok(mut live) = LIVE_PICK.lock() {
        *live = None;
    }
}

#[cfg(windows)]
fn poll_screen_pick_win() -> Option<PickUpdate> {
    let mut live = LIVE_PICK.lock().ok()?;
    let live = live.as_mut()?;
    Some(PickUpdate {
        preview: live.preview,
        outcome: live.outcome.take(),
    })
}

#[cfg(windows)]
fn publish_pick_ignore_win(ignore: Option<PixelRect>) {
    if let Ok(mut live) = LIVE_PICK.lock()
        && let Some(live) = live.as_mut()
    {
        live.ignore = ignore;
    }
}

#[cfg(windows)]
fn ensure_pick_thread() {
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        std::thread::Builder::new()
            .name("screen-eyedropper".into())
            .spawn(run_pick_thread)
            .ok();
    });
    for _ in 0..200 {
        if PICK_THREAD_READY.load(std::sync::atomic::Ordering::Acquire) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[cfg(windows)]
fn run_pick_thread() {
    unsafe {
        let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), std::ptr::null_mut(), 0);
        let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_hook), std::ptr::null_mut(), 0);
        PICK_THREAD_READY.store(true, std::sync::atomic::Ordering::Release);
        if mouse.is_null() && keyboard.is_null() {
            log::warn!("Screen eyedropper could not install a global input hook");
            return;
        }
        let mut msg = std::mem::zeroed::<Msg>();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !mouse.is_null() {
            UnhookWindowsHookEx(mouse);
        }
        if !keyboard.is_null() {
            UnhookWindowsHookEx(keyboard);
        }
    }
}

#[cfg(windows)]
unsafe extern "system" fn mouse_hook(code: i32, wparam: usize, lparam: isize) -> isize {
    if code != HC_ACTION {
        return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
    }
    let info = unsafe { (lparam as *const MsllHook).as_ref() };
    if let Some(info) = info {
        let message = wparam as u32;
        if message == WM_MOUSEMOVE && !should_sample_move(info.time) {
            return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
        }
        if handle_mouse(message, info.pt.x, info.pt.y) {
            return 1;
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

#[cfg(windows)]
unsafe extern "system" fn key_hook(code: i32, wparam: usize, lparam: isize) -> isize {
    if code != HC_ACTION {
        return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
    }
    let info = unsafe { (lparam as *const KbdllHook).as_ref() };
    if (wparam as u32 == WM_KEYDOWN || wparam as u32 == WM_SYSKEYDOWN)
        && let Some(info) = info
        && info.vk_code == VK_ESCAPE as u32
        && cancel_pick()
    {
        return 1;
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

#[cfg(windows)]
fn should_sample_move(time: u32) -> bool {
    static LAST_MS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let last = LAST_MS.load(std::sync::atomic::Ordering::Relaxed);
    if time.wrapping_sub(last) < 16 {
        return false;
    }
    LAST_MS.store(time, std::sync::atomic::Ordering::Relaxed);
    true
}

/// Returns true when the click should not be delivered to the window under the cursor.
#[cfg(windows)]
fn handle_mouse(message: u32, x: i32, y: i32) -> bool {
    let Ok(mut guard) = LIVE_PICK.lock() else {
        return false;
    };
    let Some(live) = guard.as_mut() else {
        return false;
    };
    if !live.active {
        return false;
    }

    if message == WM_LBUTTONUP {
        live.armed = true;
        return false;
    }

    if message == WM_MOUSEMOVE {
        let ctx = live.ctx.clone();
        drop(guard);
        if let Some(rgb) = sample_screen_pixel(x, y) {
            if let Ok(mut guard) = LIVE_PICK.lock()
                && let Some(live) = guard.as_mut()
                && live.active
            {
                live.preview = rgb;
            }
        }
        ctx.request_repaint();
        return false;
    }

    if message == WM_RBUTTONDOWN && live.armed {
        let ctx = finish_pick(live, EyeOutcome::Cancelled);
        drop(guard);
        ctx.request_repaint();
        return true;
    }

    if message == WM_LBUTTONDOWN && live.armed {
        let ignored = live.ignore.is_some_and(|rect| {
            x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
        });
        if ignored {
            return false;
        }
        drop(guard);
        let Some(rgb) = sample_screen_pixel(x, y) else {
            return false;
        };
        if let Ok(mut guard) = LIVE_PICK.lock()
            && let Some(live) = guard.as_mut()
            && live.active
            && live.armed
        {
            let ctx = finish_pick(live, EyeOutcome::Picked(rgb));
            drop(guard);
            ctx.request_repaint();
            return true;
        }
    }
    false
}

#[cfg(windows)]
fn finish_pick(live: &mut LivePick, outcome: EyeOutcome) -> Context {
    if let EyeOutcome::Picked(rgb) = outcome {
        live.preview = rgb;
    }
    live.outcome = Some(outcome);
    live.active = false;
    live.ctx.clone()
}

#[cfg(windows)]
fn cancel_pick() -> bool {
    let Ok(mut guard) = LIVE_PICK.lock() else {
        return false;
    };
    let Some(live) = guard.as_mut() else {
        return false;
    };
    if !live.active {
        return false;
    }
    let ctx = finish_pick(live, EyeOutcome::Cancelled);
    drop(guard);
    ctx.request_repaint();
    true
}

#[cfg(windows)]
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
    fn CreateCompatibleBitmap(hdc: Hdc, cx: i32, cy: i32) -> Hbitmap;
    fn SelectObject(hdc: Hdc, object: Hgdiobj) -> Hgdiobj;
    fn BitBlt(
        hdc: Hdc,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdc_src: Hdc,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> i32;
    fn GetPixel(hdc: Hdc, x: i32, y: i32) -> u32;
    fn DeleteObject(object: Hgdiobj) -> i32;
    fn DeleteDC(hdc: Hdc) -> i32;
}

#[cfg(test)]
mod tests {
    use super::parse_hex;

    #[test]
    fn parses_plain_hex() {
        let parsed = parse_hex("c95050").unwrap();
        assert_eq!(parsed.rgb, [0xC9, 0x50, 0x50]);
        assert!(parsed.alpha.is_none());
    }

    #[test]
    fn parses_hash_and_short_form() {
        let parsed = parse_hex("#C95050").unwrap();
        assert_eq!(parsed.rgb, [0xC9, 0x50, 0x50]);

        let short = parse_hex("c95").unwrap();
        assert_eq!(short.rgb, [0xCC, 0x99, 0x55]);
    }

    #[test]
    fn parses_alpha_and_rejects_junk() {
        let parsed = parse_hex("c95050ff").unwrap();
        assert_eq!(parsed.alpha, Some(0xFF));
        assert!(parse_hex("").is_none());
        assert!(parse_hex("red").is_none());
        assert!(parse_hex("c9505").is_none());
    }
}
