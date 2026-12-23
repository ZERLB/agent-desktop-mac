use super::*;

#[test]
fn long_travel_still_presents_the_drag_phase_within_the_default_timeout() {
    for travel in [(1_000, 1_200), (2_000, 2_300), (2_500, 2_500)] {
        let mut adapter = DragCaptureAdapter::new();
        adapter.travel_render_ms = travel.1;
        let mut motion = crate::CursorMotionProfile::default();
        motion.set_travel_ms(travel.0, travel.1);
        let config = crate::CursorOverlayConfig::enabled(None, 6)
            .and_then(|config| config.with_motion(motion))
            .expect("valid config");
        let context = CommandContext::default()
            .with_headed(true)
            .with_cursor_overlay_session("test-session", config);

        execute(xy_args(None), &adapter, &context).expect("drag succeeds");

        let phases: Vec<_> = adapter
            .presented
            .lock()
            .unwrap()
            .iter()
            .filter_map(CursorOverlayControl::instruction)
            .map(|instruction| instruction.phase())
            .collect();
        assert!(
            phases.contains(&crate::CursorPhase::Drag),
            "travel {travel:?} presented {phases:?}"
        );
    }
}
