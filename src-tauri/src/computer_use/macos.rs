use super::super::{Focus, Frame, Permissions};
use crate::error::AppError;
use live_hub_core::computer_use::Action;
use screencapturekit::{
    async_api::{AsyncSCScreenshotManager, AsyncSCShareableContent},
    prelude::*,
    screenshot_manager::CGImageExt,
};
use std::{ffi::c_void, ptr};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Point {
    x: f64,
    y: f64,
}
#[repr(C)]
struct Size {
    width: f64,
    height: f64,
}
#[repr(C)]
struct Rect {
    origin: Point,
    size: Size,
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(display: u32) -> Rect;
    fn CGEventCreateMouseEvent(
        source: *const c_void,
        kind: u32,
        point: Point,
        button: u32,
    ) -> *mut c_void;
    fn CGEventCreateScrollWheelEvent(
        source: *const c_void,
        units: u32,
        count: u32,
        wheel: i32,
        ...
    ) -> *mut c_void;
    fn CGEventSetLocation(event: *mut c_void, point: Point);
    fn CGEventPost(tap: u32, event: *mut c_void);
    fn CFRelease(value: *const c_void);
    fn livehub_replace_focused_text(text: *const std::ffi::c_char, expected: *const Focus) -> bool;
    fn livehub_agent_focus(focus: *mut Focus) -> bool;
    fn livehub_agent_supported() -> bool;
}

fn fail(reason: &str) -> AppError {
    AppError::Settings(reason.into())
}

pub fn permissions() -> Permissions {
    Permissions {
        supported: unsafe { livehub_agent_supported() },
        screen: crate::audio::authorized(),
        accessibility: unsafe { AXIsProcessTrusted() },
    }
}

pub fn request() -> Result<(), AppError> {
    if !permissions().screen {
        crate::audio::open_preferences()?;
    } else if !permissions().accessibility {
        std::process::Command::new("/usr/bin/open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
            .spawn()
            .map_err(|_| AppError::Permission)?;
    }
    Ok(())
}

pub async fn capture() -> Result<Frame, AppError> {
    let access = permissions();
    if !access.supported {
        return Err(AppError::Unsupported);
    }
    if !access.screen {
        return Err(AppError::Permission);
    }
    let id = unsafe { CGMainDisplayID() };
    let bounds = unsafe { CGDisplayBounds(id) };
    if bounds.size.width <= 0.0 || bounds.size.height <= 0.0 {
        return Err(fail("No active display"));
    }
    let content = AsyncSCShareableContent::get()
        .await
        .map_err(|_| fail("Screen capture unavailable"))?;
    let displays = content.displays();
    let display = displays
        .iter()
        .find(|d| d.display_id() == id)
        .ok_or_else(|| fail("Primary display changed"))?;
    let apps = content.applications();
    let excluded: Vec<_> = apps
        .iter()
        .filter(|app| crate::audio::is_self_app(&app.bundle_identifier()))
        .collect();
    let filter = SCContentFilter::create()
        .with_display(display)
        .with_excluding_applications(&excluded, &[])
        .build()
        .map_err(|_| fail("Screen filter failed"))?;
    let width = (bounds.size.width.min(1440.0)) as u32;
    let height = ((width as f64 * bounds.size.height / bounds.size.width)
        .round()
        .max(1.0)) as u32;
    if height > 2000 {
        return Err(fail("Display aspect ratio unsupported"));
    }
    let config = SCStreamConfiguration::new()
        .with_width(width)
        .with_height(height)
        .with_shows_cursor(false);
    let image = AsyncSCScreenshotManager::capture_image(&filter, &config)
        .await
        .map_err(|_| fail("Screenshot unavailable"))?;
    let rgba = image
        .rgba_data()
        .map_err(|_| fail("Screenshot pixels unavailable"))?;
    if image.width() != width as usize
        || image.height() != height as usize
        || rgba.len() != (width * height * 4) as usize
    {
        return Err(fail("Unexpected screenshot geometry"));
    }
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&rgba))
            .map_err(|_| fail("Screenshot encoding failed"))?;
    }
    let mut focus = Focus::default();
    let focus = unsafe { livehub_agent_focus(&mut focus) }
        .then_some(focus)
        .filter(|f| {
            f.x >= bounds.origin.x
                && f.y >= bounds.origin.y
                && f.x + f.width <= bounds.origin.x + bounds.size.width
                && f.y + f.height <= bounds.origin.y + bounds.size.height
        });
    Ok(Frame {
        id,
        width,
        height,
        focus,
        bounds: [
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.width,
            bounds.size.height,
        ],
        rgba,
        png,
    })
}

fn point(frame: &Frame, x: u16, y: u16) -> Point {
    Point {
        x: frame.bounds[0] + frame.bounds[2] * f64::from(x) / 1000.0,
        y: frame.bounds[1] + frame.bounds[3] * f64::from(y) / 1000.0,
    }
}

unsafe fn post(event: *mut c_void) -> Result<(), AppError> {
    if event.is_null() {
        return Err(fail("Native input unavailable"));
    }
    CGEventPost(0, event);
    CFRelease(event);
    Ok(())
}

pub fn execute(action: &Action, frame: &Frame) -> Result<(), AppError> {
    if !permissions().accessibility {
        return Err(fail("Enable Accessibility for LiveHub"));
    }
    if unsafe { CGMainDisplayID() } != frame.id {
        return Err(fail("Primary display changed"));
    }
    unsafe {
        match action {
            Action::Click { x, y } => {
                let p = point(frame, *x, *y);
                let down = CGEventCreateMouseEvent(ptr::null(), 1, p, 0);
                let up = CGEventCreateMouseEvent(ptr::null(), 2, p, 0);
                if down.is_null() || up.is_null() {
                    if !down.is_null() {
                        CFRelease(down);
                    }
                    if !up.is_null() {
                        CFRelease(up);
                    }
                    return Err(fail("Native click unavailable"));
                }
                post(down)?;
                post(up)?;
            }
            Action::Scroll { x, y, lines } => {
                let event = CGEventCreateScrollWheelEvent(ptr::null(), 1, 1, i32::from(*lines));
                if event.is_null() {
                    return Err(fail("Native scroll unavailable"));
                }
                CGEventSetLocation(event, point(frame, *x, *y));
                post(event)?;
            }
            Action::ReplaceText { text } => {
                let text =
                    std::ffi::CString::new(text.as_str()).map_err(|_| fail("Invalid text"))?;
                let focus = frame
                    .focus
                    .as_ref()
                    .ok_or_else(|| fail("No editable field in captured screen"))?;
                if !livehub_replace_focused_text(text.as_ptr(), focus) {
                    return Err(fail(
                        "Focused control is not a non-password editable text field",
                    ));
                }
            }
            Action::Done => {}
        }
    }
    Ok(())
}
