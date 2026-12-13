use crate::ffi_try::trap_panic_void;
use crate::types::AdImageBuffer;

/// Frees an image buffer returned by `ad_screenshot` or
/// `ad_screenshot_window_exact`. Null, foreign, and already-freed pointers are
/// ignored, so freeing the same handle twice is a no-op instead of a second
/// `Box::from_raw` on a released allocation.
///
/// # Safety
/// `buf` must be null or a pointer previously returned by a screenshot
/// entrypoint that has not been freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ad_image_buffer_free(buf: *mut AdImageBuffer) {
    trap_panic_void(|| unsafe {
        if crate::resource::take_allocation(crate::resource::AllocationKind::ImageBuffer, buf)
            .is_some()
        {
            drop(Box::from_raw(buf));
        }
    })
}

#[cfg(test)]
#[path = "free_tests.rs"]
mod tests;
