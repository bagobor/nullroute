//! The synthesised sound bank keeps the promises `render` documents.

use nullroute::audio::synth::{SoundId, render};

/// Largest first/last sample allowed (clicks at the ends are audible).
const EDGE: f32 = 1e-3;

#[test]
fn every_sound_is_finite_normalised_deterministic_and_click_free() {
    for id in SoundId::ALL {
        let v = render(id);
        assert!(!v.is_empty(), "{id:?} is empty");
        assert!(v.iter().all(|s| s.is_finite()), "{id:?} has NaN or inf");
        let peak = v.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((0.5..=1.0).contains(&peak), "{id:?} peak {peak}");
        assert!(v[0].abs() < EDGE, "{id:?} starts at {}", v[0]);
        assert!(
            v[v.len() - 1].abs() < EDGE,
            "{id:?} ends at {}",
            v[v.len() - 1]
        );
        assert_eq!(v, render(id), "{id:?} differs between renders");
    }
}
