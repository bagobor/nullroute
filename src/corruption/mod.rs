//! Sector corruption: the value, its symptoms, and the world's response. (Stage 3.)

use crate::common::CorruptionView;
use crate::config::Tune;
use crate::rules::corruption;
use bevy::prelude::*;

/// The true corruption value of the current sector.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct Corruption {
    /// 0..100.
    pub value: f32,
}

fn publish(c: Res<Corruption>, tune: Res<Tune>, mut view: ResMut<CorruptionView>) {
    view.value = c.value;
    view.symptoms = corruption::symptoms(c.value, &tune.corruption);
}

/// Corruption value and symptoms.
pub struct CorruptionPlugin;

impl Plugin for CorruptionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Corruption>()
            .add_systems(Update, publish);
    }
}
