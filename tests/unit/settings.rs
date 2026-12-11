//! Player settings: parsing saved files, clamping and menu steps.

use nullroute::config::{SENSITIVITY_RANGE, Settings};

#[test]
fn settings_round_trip_through_ron() {
    let s = Settings {
        sensitivity: 1.7,
        volume: 0.3,
        reduce_effects: true,
    };
    assert_eq!(Settings::from_ron(&s.to_ron()), s);
}

#[test]
fn unreadable_or_partial_files_fall_back_to_defaults() {
    assert_eq!(Settings::from_ron("not ron at all"), Settings::default());
    let partial = Settings::from_ron("(volume: 0.5)");
    assert_eq!(partial.volume, 0.5);
    assert_eq!(partial.sensitivity, Settings::default().sensitivity);
}

#[test]
fn out_of_range_values_are_clamped() {
    let s = Settings::from_ron("(sensitivity: 99.0, volume: -3.0)");
    assert_eq!(s.sensitivity, SENSITIVITY_RANGE.1);
    assert_eq!(s.volume, 0.0);
}

#[test]
fn menu_steps_move_by_a_tenth_and_stop_at_the_ends() {
    let mut s = Settings {
        volume: 0.9,
        ..Default::default()
    };
    s.nudge_volume(1.0);
    assert_eq!(s.volume, 1.0);
    s.nudge_volume(1.0);
    assert_eq!(s.volume, 1.0, "stops at the top");
    s.sensitivity = 1.0;
    s.nudge_sensitivity(-1.0);
    assert!((s.sensitivity - 0.9).abs() < 1e-6, "{}", s.sensitivity);
}
