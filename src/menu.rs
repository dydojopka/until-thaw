use bevy::{
    camera::visibility::RenderLayers, ecs::schedule::common_conditions::resource_equals, prelude::*,
};

use crate::{
    blender_scene::MENU_LAYER,
    render::{HEIGHT, View, WIDTH},
};

pub fn register(app: &mut App) {
    app.add_systems(Update, animate.run_if(resource_equals(View::Menu)));
}

pub struct WeatherPlacement {
    pub root: Entity,
    pub camera: Entity,
    pub fire: Entity,
    pub fov: f32,
}

pub fn prepare(
    In(placement): In<WeatherPlacement>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    children: Query<&Children>,
    nodes: Query<(&Name, &Transform)>,
) {
    for entity in children.iter_descendants(placement.root) {
        let Ok((name, rest)) = nodes.get(entity) else {
            continue;
        };
        if let Some(index) = name
            .as_str()
            .strip_prefix("Flame_")
            .and_then(|i| i.parse::<u32>().ok())
        {
            let phase = [0.3, 2.7, 4.3, 1.1, 3.5]
                .get(index as usize)
                .copied()
                .unwrap_or_else(|| random(index, 20) * std::f32::consts::TAU);
            commands.entity(entity).insert(Flame { rest: *rest, phase });
        }
    }

    let streak = meshes.add(Rectangle::new(1.0, 1.0));
    let [distant_snow, close_snow, ember] =
        [[110, 146, 174], [178, 205, 221], [255, 166, 57]].map(|[r, g, b]| {
            materials.add(StandardMaterial {
                base_color: Color::srgb_u8(r, g, b),
                unlit: true,
                ..default()
            })
        });
    let view_height = 2.0 * (placement.fov / 2.0).tan();
    let view_width = view_height * WIDTH as f32 / HEIGHT as f32;
    for i in 0..540 {
        let distance = 5.0 + 43.0 * random(i, 7);
        let width = distance * view_width * 1.16;
        let height = distance * view_height * 1.17;
        let (material, length) = if distance < 17.0 {
            (&close_snow, 0.016 + 0.022 * random(i, 2))
        } else {
            (&distant_snow, 0.009 + 0.017 * random(i, 2))
        };
        let thickness = 0.005 + 0.006 * random(i, 6);
        let velocity =
            distance * Vec2::new(0.20 + 0.22 * random(i, 10), -0.045 - 0.065 * random(i, 11));
        commands.spawn((
            object(
                &streak,
                material,
                Transform::from_scale(Vec3::new(length * distance, thickness * distance, 1.0))
                    .with_rotation(Quat::from_rotation_z(velocity.y.atan2(velocity.x))),
            ),
            ChildOf(placement.camera),
            Particle {
                origin: Vec3::new(-width * 0.5, -height * 0.5, -distance),
                span: Vec2::new(width, height),
                phase: Vec2::new(random(i, 8), random(i, 9)),
                velocity,
                wind_sway: 0.36,
            },
        ));
    }
    for i in 0..13 {
        let size = 0.030 + 0.040 * random(i, 12);
        commands.spawn((
            object(&streak, &ember, Transform::from_scale(Vec3::splat(size))),
            ChildOf(placement.fire),
            Particle {
                origin: Vec3::new(-0.35, 1.05, -0.04 + random(i, 13) * 0.48),
                span: Vec2::new(2.25, 3.0),
                phase: Vec2::new(random(i, 14) * 0.30, random(i, 15)),
                velocity: Vec2::new(0.40 + random(i, 16) * 0.45, 0.64 + random(i, 17) * 1.4),
                wind_sway: 0.32,
            },
        ));
    }
}

fn object(
    mesh: &Handle<Mesh>,
    material: &Handle<StandardMaterial>,
    transform: Transform,
) -> impl Bundle {
    (
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material.clone()),
        transform,
        RenderLayers::layer(MENU_LAYER),
    )
}

#[derive(Component)]
struct Flame {
    rest: Transform,
    phase: f32,
}

#[derive(Component)]
struct Particle {
    origin: Vec3,
    span: Vec2,
    phase: Vec2,
    velocity: Vec2,
    wind_sway: f32,
}

fn animate(
    time: Res<Time>,
    mut elapsed: Local<f32>,
    mut flames: Query<(&Flame, &mut Transform)>,
    mut particles: Query<(&Particle, &mut Transform), Without<Flame>>,
) {
    *elapsed += time.delta_secs();
    let gust = (*elapsed * 1.3).sin() * 0.18 + (*elapsed * 2.6).sin() * 0.05;
    for (flame, mut transform) in &mut flames {
        let cycle = *elapsed * 7.4 + flame.phase;
        transform.scale = flame.rest.scale
            * Vec3::new(
                1.0 + cycle.cos() * 0.10,
                1.0 + cycle.sin() * 0.13 + (cycle * 1.68).cos() * 0.08,
                1.0,
            );
        transform.rotation = flame.rest.rotation
            * Quat::from_rotation_z(-0.24 - gust * 0.40 + (cycle * 0.68).sin() * 0.16)
            * Quat::from_rotation_y(flame.phase);
    }
    for (particle, mut transform) in &mut particles {
        let progress = particle.phase
            + particle.velocity * *elapsed / particle.span
            + Vec2::new(gust * particle.wind_sway, 0.0);
        let distance = progress.rem_euclid(Vec2::ONE) * particle.span;
        transform.translation = particle.origin + distance.extend(0.0);
    }
}

pub(crate) fn random(index: u32, channel: u32) -> f32 {
    let n = index.wrapping_mul(0x9e37_79b9) ^ channel.wrapping_mul(0x85eb_ca6b);
    let n = (n ^ (n >> 16)).wrapping_mul(0x7feb_352d);
    ((n ^ (n >> 15)) & 0xffff) as f32 / 65_536.0
}
