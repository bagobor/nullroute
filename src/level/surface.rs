//! The world-surface material: `StandardMaterial` extended with data traces, the scan
//! wavefront and corruption tears (`shaders/mat_env_surface.wesl`).

use super::geometry::Surface;
use crate::common::{CorruptionView, ScanField};
use crate::config::Settings;
use crate::shaders;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

/// Corruption colour, reserved for the enemy and everything it touches.
pub const CORRUPTION_RGB: LinearRgba = LinearRgba::rgb(1.0, 0.08, 0.55);

/// Uniform block shared with the shader.
#[derive(ShaderType, Clone, Copy, Debug, Default, Reflect)]
pub struct SurfaceParams {
    /// rgb accent, w trace intensity.
    pub accent: Vec4,
    /// xyz scan origin, w radius.
    pub scan: Vec4,
    /// x strength, y age, z ceiling, w surface kind.
    pub scan2: Vec4,
    /// x tear, y flicker, z glitch, w time.
    pub corrupt: Vec4,
    /// rgb corruption colour, w reduce-effects flag.
    pub magenta: Vec4,
}

/// The extension half of the material.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct SurfaceExt {
    /// Parameters.
    #[uniform(100)]
    pub params: SurfaceParams,
}

impl MaterialExtension for SurfaceExt {
    fn fragment_shader() -> ShaderRef {
        shaders::SURFACE.into()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        shaders::SURFACE.into()
    }
}

/// The full world-surface material.
pub type SurfaceMaterial = ExtendedMaterial<StandardMaterial, SurfaceExt>;

/// One material per surface class for the current sector.
#[derive(Resource, Debug, Default)]
pub struct SurfaceMaterials {
    handles: Vec<(Surface, Handle<SurfaceMaterial>, f32)>,
}

/// Scales every surface's accent traces (1 = the sector's own level). The boss arena
/// dims them when its lights die.
#[derive(Resource, Debug, Clone, Copy)]
pub struct TraceLevel(pub f32);

impl Default for TraceLevel {
    fn default() -> Self {
        Self(1.0)
    }
}

impl SurfaceMaterials {
    /// Handle for a surface class (empty handle before the first build).
    pub fn get(&self, s: Surface) -> Handle<SurfaceMaterial> {
        self.handles
            .iter()
            .find(|(k, ..)| *k == s)
            .map(|(_, h, _)| h.clone())
            .unwrap_or_default()
    }

    /// Creates the materials for a sector with the given accent.
    pub fn rebuild(
        &mut self,
        assets: &mut Assets<SurfaceMaterial>,
        accent: LinearRgba,
        ceiling: f32,
    ) {
        self.handles.clear();
        let specs = [
            (Surface::Wall, 0.035, 0.55, 0.4, 1.0, 0.0),
            (Surface::Floor, 0.025, 0.38, 0.5, 1.0, 1.0),
            (Surface::Ceiling, 0.015, 0.8, 0.1, 0.7, 2.0),
            (Surface::Rack, 0.04, 0.45, 0.6, 1.1, 3.0),
            (Surface::Stack, 0.03, 0.4, 0.7, 1.2, 4.0),
        ];
        for (surface, albedo, rough, metal, intensity, kind) in specs {
            let mat = SurfaceMaterial {
                base: StandardMaterial {
                    base_color: Color::linear_rgb(albedo, albedo, albedo * 1.08),
                    perceptual_roughness: rough,
                    metallic: metal,
                    reflectance: 0.35,
                    ..default()
                },
                extension: SurfaceExt {
                    params: SurfaceParams {
                        accent: Vec4::new(accent.red, accent.green, accent.blue, intensity * 2.2),
                        scan: Vec4::ZERO,
                        scan2: Vec4::new(0.0, 0.0, ceiling, kind),
                        corrupt: Vec4::ZERO,
                        magenta: Vec4::new(
                            CORRUPTION_RGB.red,
                            CORRUPTION_RGB.green,
                            CORRUPTION_RGB.blue,
                            0.0,
                        ),
                    },
                },
            };
            self.handles
                .push((surface, assets.add(mat), intensity * 2.2));
        }
    }
}

/// Pushes time, scan and corruption into every surface material each frame.
fn update_surfaces(
    time: Res<Time>,
    scan: Res<ScanField>,
    corruption: Res<CorruptionView>,
    settings: Res<Settings>,
    surfaces: Res<SurfaceMaterials>,
    traces: Res<TraceLevel>,
    mut assets: ResMut<Assets<SurfaceMaterial>>,
) {
    let t = time.elapsed_secs_wrapped();
    let s = corruption.symptoms;
    for (_, h, trace) in &surfaces.handles {
        if let Some(mut m) = assets.get_mut(h) {
            let p = &mut m.extension.params;
            p.accent.w = trace * traces.0;
            p.scan = scan.origin.extend(scan.radius);
            p.scan2.x = scan.strength;
            p.scan2.y = scan.age;
            p.corrupt = Vec4::new(s.tear, s.flicker, s.glitch, t);
            p.magenta.w = if settings.reduce_effects { 1.0 } else { 0.0 };
        }
    }
}

/// Registers the material.
pub struct SurfacePlugin;

impl Plugin for SurfacePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<SurfaceMaterial>::default())
            .init_resource::<SurfaceMaterials>()
            .init_resource::<TraceLevel>()
            .add_systems(PostUpdate, update_surfaces);
    }
}
