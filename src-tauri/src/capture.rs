use std::time::Instant;

use base64::Engine;
use tauri::webview::WebviewWindowBuilder;
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Position, Runtime, Size, State,
    WebviewUrl,
};
use crate::clipboard;
use crate::config::save_offline_bytes;
use crate::state::{AppState, CapturedDesktop};

const OVERLAY_LABEL: &str = "overlay-desktop";

struct VirtualBounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl VirtualBounds {
    fn is_valid(&self) -> bool {
        self.width >= 2.0 && self.height >= 2.0
    }
}

#[derive(Debug, serde::Serialize)]
pub struct SelectionResult {
    pub width: u32,
    pub height: u32,
    pub webp_base64: Option<String>,
}

struct RawShot {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

fn virtual_bounds() -> Result<VirtualBounds, String> {
    let monitors = xcap::Monitor::all().map_err(|e| format!("Failed to list monitors: {e}"))?;
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for monitor in &monitors {
        let scale = monitor.scale_factor().unwrap_or(1.0) as f64;
        let x = monitor.x().unwrap_or(0) as f64 / scale;
        let y = monitor.y().unwrap_or(0) as f64 / scale;
        let w = monitor.width().unwrap_or(0) as f64 / scale;
        let h = monitor.height().unwrap_or(0) as f64 / scale;
        if w < 2.0 || h < 2.0 {
            continue;
        }
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x + w);
        max_y = max_y.max(y + h);
    }

    if !min_x.is_finite() || !min_y.is_finite() {
        return Err("No monitor found".to_string());
    }

    let bounds = VirtualBounds {
        x: min_x,
        y: min_y,
        width: max_x - min_x,
        height: max_y - min_y,
    };
    if !bounds.is_valid() {
        return Err("Invalid monitor geometry".to_string());
    }
    Ok(bounds)
}

pub fn prewarm_overlay<R: Runtime>(app: &AppHandle<R>) {
    match virtual_bounds() {
        Ok(bounds) => ensure_overlay_window(app, &bounds),
        Err(err) => eprintln!("[ssdp] {err}"),
    }
}

fn ensure_overlay_window<R: Runtime>(app: &AppHandle<R>, bounds: &VirtualBounds) {
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = window.set_position(Position::Logical(LogicalPosition::new(bounds.x, bounds.y)));
        let _ = window.set_size(Size::Logical(LogicalSize::new(bounds.width, bounds.height)));
        return;
    }

    let url = WebviewUrl::App("overlay.html".into());
    let built = WebviewWindowBuilder::new(app, OVERLAY_LABEL, url)
        .title("SSDP - Select region")
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .background_color(tauri::window::Color(11, 18, 32, 255))
        .position(bounds.x, bounds.y)
        .inner_size(bounds.width, bounds.height)
        .visible(false)
        .build();

    if let Err(err) = built {
        eprintln!("[ssdp] overlay prewarm failed: {err}");
    }
}

fn hide_overlay<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = window.hide();
    }
}

fn capture_monitor_raw(id: u32) -> Option<RawShot> {
    let monitors = xcap::Monitor::all().ok()?;
    let monitor = monitors.into_iter().find(|m| m.id().ok() == Some(id))?;
    let image = monitor.capture_image().ok()?;
    Some(RawShot {
        x: monitor.x().ok()?,
        y: monitor.y().ok()?,
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    })
}

fn capture_virtual_desktop() -> Result<CapturedDesktop, String> {
    let t0 = Instant::now();
    let monitors = xcap::Monitor::all().map_err(|e| format!("Failed to list monitors: {e}"))?;
    let ids: Vec<u32> = monitors.iter().filter_map(|m| m.id().ok()).collect();
    if ids.is_empty() {
        return Err("No monitor found".to_string());
    }
    drop(monitors);

    let shots: Vec<RawShot> = std::thread::scope(|scope| {
        let handles: Vec<_> = ids
            .iter()
            .map(|&id| scope.spawn(move || capture_monitor_raw(id)))
            .collect();
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok().flatten())
            .collect()
    });
    let t_capture = t0.elapsed();

    if shots.is_empty() {
        return Err("No monitor could be captured".to_string());
    }

    let min_x = shots.iter().map(|s| s.x).min().unwrap_or(0);
    let min_y = shots.iter().map(|s| s.y).min().unwrap_or(0);
    let max_x = shots
        .iter()
        .map(|s| s.x + s.width as i32)
        .max()
        .unwrap_or(min_x + 1);
    let max_y = shots
        .iter()
        .map(|s| s.y + s.height as i32)
        .max()
        .unwrap_or(min_y + 1);

    let total_w = (max_x - min_x).max(1) as u32;
    let total_h = (max_y - min_y).max(1) as u32;

    let mut canvas = vec![0u8; total_w as usize * total_h as usize * 4];
    for shot in &shots {
        let ox = (shot.x - min_x).max(0) as u32;
        let oy = (shot.y - min_y).max(0) as u32;
        let copy_w = shot.width.min(total_w.saturating_sub(ox)) as usize;
        if copy_w == 0 {
            continue;
        }
        let row_bytes = copy_w * 4;
        for row in 0..shot.height {
            let dst_y = oy + row;
            if dst_y >= total_h {
                break;
            }
            let src_start = (row as usize) * (shot.width as usize) * 4;
            let dst_start = ((dst_y as usize) * (total_w as usize) + (ox as usize)) * 4;
            canvas[dst_start..dst_start + row_bytes]
                .copy_from_slice(&shot.rgba[src_start..src_start + row_bytes]);
        }
    }

    let t_compose = t0.elapsed();

    let mut jpeg = Vec::new();
    jpeg_encoder::Encoder::new(&mut jpeg, 80)
        .encode(
            &canvas,
            total_w as u16,
            total_h as u16,
            jpeg_encoder::ColorType::Rgba,
        )
        .map_err(|e| format!("JPEG encode failed: {e}"))?;
    let jpeg_data_url = format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(jpeg)
    );
    eprintln!(
        "[ssdp] capture={}ms compose={}ms jpeg+base64={}ms ({}x{})",
        t_capture.as_millis(),
        (t_compose - t_capture).as_millis(),
        (t0.elapsed() - t_compose).as_millis(),
        total_w,
        total_h
    );

    Ok(CapturedDesktop {
        width: total_w,
        height: total_h,
        rgba: canvas,
        jpeg_data_url,
    })
}

pub fn begin_region_selection<R: Runtime>(app: &AppHandle<R>) {
    let started = Instant::now();
    hide_overlay(app);
    {
        let state = app.state::<AppState>();
        *state.capture.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    let bounds = match virtual_bounds() {
        Ok(bounds) => bounds,
        Err(err) => {
            let _ = app.emit("screenshot-error", err);
            return;
        }
    };

    let capture = match capture_virtual_desktop() {
        Ok(capture) => capture,
        Err(err) => {
            eprintln!("[ssdp] {err}");
            let _ = app.emit("screenshot-error", err);
            return;
        }
    };

    ensure_overlay_window(app, &bounds);

    {
        let state = app.state::<AppState>();
        *state.capture.lock().unwrap_or_else(|e| e.into_inner()) = Some(capture);
    }

    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = window.show();
        let _ = window.set_focus();
        let _ = app.emit_to(OVERLAY_LABEL, "overlay-show", ());
        eprintln!(
            "[ssdp] overlay shown in {} ms",
            started.elapsed().as_millis()
        );
    } else {
        let _ = app.emit(
            "screenshot-error",
            "Could not open selection overlay".to_string(),
        );
    }
}

#[tauri::command]
pub fn get_overlay_snapshot(state: State<'_, AppState>) -> Result<String, String> {
    let guard = state.capture.lock().unwrap_or_else(|e| e.into_inner());
    let cap = guard
        .as_ref()
        .ok_or_else(|| "No screenshot available".to_string())?;
    Ok(cap.jpeg_data_url.clone())
}

#[tauri::command]
pub fn cancel_selection(app: AppHandle, state: State<'_, AppState>) {
    hide_overlay(&app);
    *state.capture.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn encode_webp(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    const TARGET_BYTES: usize = 600 * 1024;
    let mut best: Option<Vec<u8>> = None;
    for quality in [82u8, 68, 55] {
        let mut out = Vec::new();
        let mut encoder = image_webp::WebPEncoder::new(&mut out);
        let mut params = image_webp::EncoderParams::default();
        params.use_lossy = true;
        params.lossy_quality = quality;
        encoder.set_params(params);
        encoder
            .encode(rgba, width, height, image_webp::ColorType::Rgba8)
            .map_err(|e| format!("WebP encode failed: {e}"))?;
        let fits = out.len() <= TARGET_BYTES;
        if best.as_ref().map_or(true, |b| out.len() < b.len()) {
            best = Some(out);
        }
        if fits {
            break;
        }
    }
    best.ok_or_else(|| "WebP encode produced no output".to_string())
}

#[tauri::command]
pub fn complete_selection(
    app: AppHandle,
    state: State<'_, AppState>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    viewport_w: f64,
    viewport_h: f64,
) -> Result<SelectionResult, String> {
    hide_overlay(&app);

    let cap = state
        .capture
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .ok_or_else(|| "Selection expired".to_string())?;

    if ![x, y, w, h, viewport_w, viewport_h]
        .iter()
        .all(|value| value.is_finite())
    {
        return Err("Invalid selection".to_string());
    }
    if viewport_w <= 0.0 || viewport_h <= 0.0 {
        return Err("Invalid viewport".to_string());
    }
    if w <= 0.0 || h <= 0.0 {
        return Err("Selection is empty".to_string());
    }

    let scale_x = cap.width as f64 / viewport_w;
    let scale_y = cap.height as f64 / viewport_h;

    let mut sx = (x * scale_x).round().max(0.0) as u32;
    let mut sy = (y * scale_y).round().max(0.0) as u32;
    let mut sw = (w * scale_x).round().max(1.0) as u32;
    let mut sh = (h * scale_y).round().max(1.0) as u32;

    if sx >= cap.width {
        sx = cap.width.saturating_sub(1);
    }
    if sy >= cap.height {
        sy = cap.height.saturating_sub(1);
    }
    if sx + sw > cap.width {
        sw = cap.width - sx;
    }
    if sy + sh > cap.height {
        sh = cap.height - sy;
    }
    if sw == 0 || sh == 0 {
        return Err("Selection is empty".to_string());
    }

    let row_bytes = sw as usize * 4;
    let mut cropped = Vec::with_capacity(row_bytes * sh as usize);
    for row in sy..(sy + sh) {
        let start = ((row * cap.width + sx) * 4) as usize;
        cropped.extend_from_slice(&cap.rgba[start..start + row_bytes]);
    }

    clipboard::copy_image(state.inner(), sw as usize, sh as usize, cropped.clone())?;

    let _ = app.emit("screenshot-copied", ());
    eprintln!("[ssdp] copied {}x{} region to clipboard", sw, sh);

    let upload_enabled = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        cfg.logged_in && !cfg.refresh_token.trim().is_empty()
    };

    let webp = encode_webp(&cropped, sw, sh)?;
    let webp_base64 = if upload_enabled {
        Some(base64::engine::general_purpose::STANDARD.encode(&webp))
    } else {
        let configured = state
            .config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .offline_save_dir
            .clone();
        match save_offline_bytes(&app, &configured, &webp) {
            Ok(path) => {
                let _ = app.emit("screenshot-saved-offline", path);
            }
            Err(err) => {
                let _ = app.emit("screenshot-offline-error", err);
            }
        }
        None
    };

    Ok(SelectionResult {
        width: sw,
        height: sh,
        webp_base64,
    })
}
