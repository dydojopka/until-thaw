use bevy::{
    camera::visibility::RenderLayers,
    math::Affine3A,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::{blender_scene::Source, menu::random};

pub const HAZE: Color = Color::srgb_u8(105, 131, 156);
const SPAN: Vec3 = Vec3::new(26.0, 14.0, 26.0);

#[derive(Component)]
pub struct Snow {
    velocity: Vec3,
    length: f32,
}

#[derive(Component)]
pub struct Spindrift(Vec3);

#[derive(Component)]
pub struct ThresholdMist(pub f32);

#[derive(Resource)]
pub struct Shelter(Affine3A);

impl Shelter {
    fn overlaps(&self, center: Vec3, half_extent: Vec3) -> bool {
        self.0
            .transform_point3(center)
            .abs()
            .cmple(Vec3::ONE + half_extent)
            .all()
    }
}

type PlumeFilter = (Without<Camera3d>, Without<Snow>);

// Мягкие края скрывают границы отдельных шлейфов снежной пыли.
fn plume_texture() -> Image {
    let size = Extent3d {
        width: 128,
        height: 48,
        ..default()
    };
    let mut pixels = Vec::new();
    for row in 0..size.height {
        for column in 0..size.width {
            let x = column as f32 / 63.5 - 1.0;
            let y = row as f32 / 23.5 - 1.0;
            let ripple = y + (x * 5.0).sin() * 0.13 + (x * 13.0).cos() * 0.04;
            let edge = (1.0 - x * x) * (1.0 - y * y);
            let density = edge
                * edge
                * (0.68 + 0.2 * (ripple * 17.0).sin() + 0.12 * (ripple * 31.0 + x).cos());
            pixels.extend([207, 227, 239, (density * 82.0) as u8]);
        }
    }
    Image::new(
        size,
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

pub fn fog() -> DistanceFog {
    DistanceFog {
        color: HAZE,
        directional_light_color: Color::NONE,
        falloff: FogFalloff::from_visibility_squared(80.0),
        ..default()
    }
}

// Небольшие шлейфы у пола привязаны к люку. Основная метель остаётся за границей укрытия.
pub fn prepare_threshold(
    In(hatch): In<Entity>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let mesh = meshes.add(Rectangle::new(1.0, 1.0));
    let material = materials.add(mist_material(&mut images));
    for offset in [0.0, 0.33, 0.66] {
        commands.spawn((
            ChildOf(hatch),
            ThresholdMist(offset),
            Visibility::Hidden,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            RenderLayers::layer(Source::Ship.layer()),
        ));
    }
}

fn mist_material(images: &mut Assets<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: Some(images.add(plume_texture())),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    }
}

pub fn prepare(
    In((wind, shelter)): In<(Vec3, Option<GlobalTransform>)>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    if let Some(shelter) = shelter {
        commands.insert_resource(Shelter(shelter.affine().inverse()));
    }
    let streak = meshes.add(Rectangle::new(1.0, 1.0));
    let mist = materials.add(mist_material(&mut images));
    for i in 0..110 {
        let position = Vec3::new(random(i, 8), random(i, 9), random(i, 10)) * SPAN * 2.0;
        let scale = Vec3::new(12.0 + 16.0 * random(i, 11), 1.0, 1.0);
        commands.spawn((
            Mesh3d(streak.clone()),
            MeshMaterial3d(mist.clone()),
            Transform::from_translation(position).with_scale(scale),
            RenderLayers::layer(Source::Location.layer()),
            Spindrift(wind * (4.0 + 6.0 * random(i, 13))),
        ));
    }
    let shades = [[178, 202, 222], [218, 235, 246], [245, 252, 255]].map(|[r, g, b]| {
        materials.add(StandardMaterial {
            base_color: Color::srgb_u8(r, g, b),
            unlit: true,
            fog_enabled: false,
            ..default()
        })
    });
    for i in 0..4600 {
        let start = Vec3::new(random(i, 1), random(i, 2), random(i, 3)) * SPAN;
        let velocity = wind * (7.0 + 9.0 * random(i, 4)) - Vec3::Y * (1.3 + 3.5 * random(i, 5));
        let width = 0.032 + 0.052 * random(i, 6);
        commands.spawn((
            Mesh3d(streak.clone()),
            MeshMaterial3d(shades[(i % 3) as usize].clone()),
            Transform::from_translation(start).with_scale(Vec3::new(1.0, width, 1.0)),
            RenderLayers::layer(Source::Location.layer()),
            Snow {
                velocity,
                length: 0.012 + 0.025 * random(i, 7),
            },
        ));
    }
}

pub fn animate(
    time: Res<Time>,
    shelter: Option<Res<Shelter>>,
    mut cameras: Query<(&Transform, &mut DistanceFog), With<Camera3d>>,
    mut flakes: Query<(&Snow, &mut Transform, &mut Visibility), Without<Camera3d>>,
    mut plumes: Query<(&Spindrift, &mut Transform, &mut Visibility), PlumeFilter>,
    mut elapsed: Local<f32>,
) {
    let Ok((camera, mut fog)) = cameras.single_mut() else {
        return;
    };
    *elapsed += time.delta_secs();
    let gust = 0.5 + 0.34 * (*elapsed * 0.87).sin() + 0.16 * (*elapsed * 2.1).sin();
    fog.falloff = FogFalloff::from_visibility_squared(120.0 - 63.0 * gust);
    let right = camera.right();
    let up = camera.up();
    let shelter = shelter.as_deref().map(|shelter| {
        let right = shelter.0.transform_vector3(*right).abs() * 0.5;
        let up = shelter.0.transform_vector3(*up).abs() * 0.5;
        (shelter, right, up)
    });
    let span = Vec3::new(60.0, 13.0, 60.0);
    let corner = camera.translation - span * 0.5;
    for (drift, mut pose, mut visible) in &mut plumes {
        let next = pose.translation + drift.0 * time.delta_secs() * (0.75 + gust);
        pose.translation = corner + (next - corner).rem_euclid(span);
        pose.rotation = camera.rotation;
        // Плавно убираем шлейфы у самой камеры и на дальней границе объёма.
        let distance = pose.translation.distance(camera.translation);
        let fade = ((distance - 2.0) / 6.0)
            .min((30.0 - distance) / 8.0)
            .clamp(0.0, 1.0);
        pose.scale.y = (1.0 + 5.0 * gust) * fade.max(0.001);
        // Шлейфы широкие, поэтому проверяем края прямоугольника, который видит камера.
        if let Some((shelter, right, up)) = shelter {
            let extent = right * pose.scale.x + up * pose.scale.y;
            visible.set_if_neq(if shelter.overlaps(pose.translation, extent) {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            });
        }
    }
    let origin = camera.translation - SPAN * 0.5;
    for (snow, mut pose, mut visible) in &mut flakes {
        let velocity = snow.velocity * Vec3::new(0.83 + gust * 0.65, 1.0, 0.9 + gust * 0.58);
        // Снег движется в мировых координатах. Возвращаем за границу только вылетевшие частицы.
        let next = pose.translation + velocity * time.delta_secs();
        pose.translation = origin + (next - origin).rem_euclid(SPAN);
        let projected = Vec2::new(right.dot(velocity), up.dot(velocity));
        pose.rotation = camera.rotation * Quat::from_rotation_z(projected.y.atan2(projected.x));
        let distance = camera.translation.distance(pose.translation);
        let width = pose.scale.y;
        pose.scale.x = (projected.length() * snow.length).max(width) * (distance * 0.52).min(1.0);
        // Радиус вокруг центра учитывает поворот снежной полосы по ветру.
        if let Some((shelter, right, up)) = shelter {
            let extent = (right + up) * pose.scale.truncate().length();
            visible.set_if_neq(if shelter.overlaps(pose.translation, extent) {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            });
        }
    }
}
