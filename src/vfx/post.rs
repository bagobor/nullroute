//! The full-screen post pass: glitch blocks, chromatic aberration, scanlines and static,
//! driven by corruption (and briefly by damage). Runs on the view-model camera, which
//! composites last, so the weapon glitches with the world.

use crate::common::CorruptionView;
use crate::config::Settings;
use crate::hud::HudDisplay;
use crate::player::camera::ViewCamera;
use crate::shaders;
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::prelude::*;
use bevy::render::{RenderApp, extract_component::ExtractComponent, render_resource::ShaderType};
use bevy::shader::ShaderRef;

/// Post-process parameters (two vec4s for alignment).
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType, Default, Debug)]
#[extract_app(RenderApp)]
pub struct PostFx {
    /// x glitch, y chromatic aberration, z scanlines, w time.
    pub a: Vec4,
    /// x hurt, y vignette, z static noise, w flicker.
    pub b: Vec4,
}

impl FullscreenMaterial for PostFx {
    fn fragment_shader() -> ShaderRef {
        shaders::POST.into()
    }
}

fn attach(add: On<Add<ViewCamera>>, mut commands: Commands) {
    commands.entity(add.entity).insert(PostFx::default());
}

fn drive(
    time: Res<Time<Real>>,
    corruption: Res<CorruptionView>,
    settings: Res<Settings>,
    hud: Res<HudDisplay>,
    mut q: Query<&mut PostFx>,
) {
    let s = corruption.symptoms;
    let calm = if settings.reduce_effects { 0.25 } else { 1.0 };
    for mut fx in &mut q {
        fx.a = Vec4::new(
            s.glitch * calm,
            (0.0006 + s.glitch * 0.004 + hud.hurt * 0.0015) * calm.max(0.5),
            0.10 + s.tear * 0.15,
            time.elapsed_secs_wrapped(),
        );
        fx.b = Vec4::new(
            hud.hurt * calm,
            0.55,
            (0.02 + s.glitch * 0.12) * calm,
            s.flicker * calm,
        );
    }
}

/// Registers the post pass.
pub struct PostPlugin;

impl Plugin for PostPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FullscreenMaterialPlugin::<PostFx>::default())
            .add_observer(attach)
            .add_systems(Update, drive);
    }
}
