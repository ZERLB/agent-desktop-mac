use crate::{
    AdapterError, AppError, ErrorCode,
    adapter::{PlatformAdapter, ScreenshotTarget},
};
use base64::Engine;
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Clone)]
pub struct ScreenshotArgs {
    pub app: Option<String>,
    pub window_id: Option<String>,
    pub screen: Option<usize>,
    pub output_path: Option<PathBuf>,
}

/// Captures with window affinity: a capture that names only an application
/// shows the window the caller last snapshotted for it, while that window exists.
pub fn execute_with_context(
    args: ScreenshotArgs,
    adapter: &dyn PlatformAdapter,
    context: &crate::context::CommandContext,
) -> Result<Value, AppError> {
    if args.screen.is_some() {
        return execute(args, adapter);
    }
    let app = args.app.clone();
    let requested = args.window_id.clone();
    super::window_affinity::with_sticky_window(
        context,
        app.as_deref(),
        requested.as_deref(),
        true,
        |window_id| {
            let mut attempt = args.clone();
            attempt.window_id = window_id.map(str::to_string);
            execute(attempt, adapter)
        },
    )
    .map(|(value, _)| value)
}

pub fn execute(args: ScreenshotArgs, adapter: &dyn PlatformAdapter) -> Result<Value, AppError> {
    let deadline = crate::Deadline::standard()?;
    let target = resolve_target(&args, adapter, deadline)?;
    let stale_frame = stale_frame_note(&target);
    let window_bounds = match &target {
        ScreenshotTarget::ExactWindow(window) => window.bounds,
        _ => None,
    };
    let buf = adapter.screenshot(target, deadline)?;

    let mut response = json!({
        "format": buf.format.as_str(),
        "width": buf.width,
        "height": buf.height,
        "scale_factor": buf.scale_factor
    });
    if let Some(bounds) = window_bounds.filter(|bounds| covers(&buf, bounds)) {
        response["bounds"] = json!(bounds);
    }
    if let Some(path) = args.output_path {
        crate::refs::write_user_file(&path, &buf.data)
            .map_err(|error| crate::refs::unwritable_output("the screenshot", &path, error))?;
        response["path"] = json!(path.to_string_lossy());
    } else {
        response["data"] = json!(base64::engine::general_purpose::STANDARD.encode(&buf.data));
    }
    if let Some(note) = stale_frame {
        response["stale_frame"] = note;
    }
    Ok(response)
}

/// Whether the image shows exactly `bounds`, so image pixel (px, py) is point
/// (px, py) divided by the scale from the window's top-left corner. A capture
/// with a shadow, or of a window that changed size meanwhile, is not reported
/// with bounds its pixels do not match.
fn covers(image: &crate::ImageBuffer, bounds: &crate::Rect) -> bool {
    let matches = |pixels: u32, points: f64| {
        (f64::from(pixels) - points * image.scale_factor).abs() <= image.scale_factor.max(1.0)
    };
    matches(image.width, bounds.width) && matches(image.height, bounds.height)
}

/// A window that is not on screen keeps the last frame it drew, so a capture
/// of it can show content the application has changed since.
fn stale_frame_note(target: &ScreenshotTarget) -> Option<Value> {
    let ScreenshotTarget::ExactWindow(window) = target else {
        return None;
    };
    let reason = if window.state.minimized == Some(true) {
        "window_minimized"
    } else if window.state.visible == Some(false) {
        "window_not_on_screen"
    } else {
        return None;
    };
    Some(json!({
        "possible": true,
        "reason": reason,
        "note": "This window is not on screen (hidden application, minimized window or another desktop), so the image can be the last frame it drew instead of its current content. Read the current state with 'snapshot' or 'get'.",
    }))
}

fn resolve_target(
    args: &ScreenshotArgs,
    adapter: &dyn PlatformAdapter,
    deadline: crate::Deadline,
) -> Result<ScreenshotTarget, AppError> {
    if args.screen.is_some() && (args.app.is_some() || args.window_id.is_some()) {
        return Err(AppError::invalid_input_with_suggestion(
            "--screen cannot be combined with --app or --window-id",
            "Choose exactly one display target or one app/window target.",
        ));
    }
    if let Some(screen) = args.screen {
        let displays = adapter.list_displays(deadline).map_err(AppError::from)?;
        if screen >= displays.len() {
            return Err(AppError::Adapter(
                AdapterError::new(
                    ErrorCode::InvalidArgs,
                    format!(
                        "Display index {screen} out of range; {} display(s) available",
                        displays.len()
                    ),
                )
                .with_suggestion(
                    "Run 'list-displays' to see the display indexes this session has, then use one of them",
                )
                .with_details(json!({
                    "display_count": displays.len(),
                    "display_ids": displays.iter().map(|display| display.id.clone()).collect::<Vec<_>>()
                }))
                .with_disposition(crate::DeliverySemantics::not_delivered()),
            ));
        }
        return Ok(ScreenshotTarget::Display {
            index: screen,
            expected: displays[screen].clone(),
        });
    }

    if args.window_id.is_some() || args.app.is_some() {
        let window = crate::system::scoped_window::resolve_scoped_window(
            args.window_id.as_deref(),
            args.app.as_deref(),
            adapter,
            deadline,
        )?;
        require_process_identity(&window)?;
        return Ok(ScreenshotTarget::ExactWindow(window));
    }

    Ok(ScreenshotTarget::FullScreen)
}

fn require_process_identity(window: &crate::WindowInfo) -> Result<(), AppError> {
    if window
        .process_instance
        .as_deref()
        .is_some_and(|instance| !instance.is_empty())
    {
        return Ok(());
    }
    Err(AppError::Adapter(
        AdapterError::new(
            ErrorCode::ActionNotSupported,
            "Matching window has incomplete process identity",
        )
        .with_suggestion("Refresh the target with 'list-windows', then retry")
        .with_disposition(crate::DeliverySemantics::not_delivered()),
    ))
}

#[cfg(test)]
#[path = "screenshot_stale_frame_tests.rs"]
mod stale_frame_tests;
