use bevy::prelude::*;

const STRESS_ROWS: usize = 6;
const STRESS_COLUMNS: usize = 10;
const BASE_OBJECTS: usize = 3;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Load {
    #[default]
    Basic,
    Stress,
}

impl Load {
    pub fn object_count(self) -> usize {
        match self {
            Self::Basic => BASE_OBJECTS,
            Self::Stress => BASE_OBJECTS + STRESS_ROWS * STRESS_COLUMNS,
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Basic => Self::Stress,
            Self::Stress => Self::Basic,
        }
    }
}

#[derive(Resource, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settings {
    pub load: Load,
    pub paused: bool,
}

#[derive(Component)]
struct Motion {
    origin: Vec3,
    phase: f32,
    speed: f32,
    amplitude: f32,
}

#[derive(Component)]
struct StressObject;

#[derive(Resource)]
struct Shapes([(Handle<Mesh>, Handle<StandardMaterial>); BASE_OBJECTS]);

pub fn register(app: &mut App) {
    app.init_resource::<Settings>()
        .add_systems(Startup, build_stage)
        .add_systems(Update, (update_load, animate).chain());
}

fn build_stage(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let shapes = Shapes([
        (
            meshes.add(Cuboid::from_length(1.45)),
            materials.add(Color::srgb_u8(255, 156, 79)),
        ),
        (
            meshes.add(Sphere::new(0.9)),
            materials.add(Color::srgb_u8(98, 205, 255)),
        ),
        (
            meshes.add(Torus::new(0.48, 1.05)),
            materials.add(Color::srgb_u8(188, 134, 255)),
        ),
    ]);

    let origins = [
        Vec3::new(-3.1, 1.3, 1.4),
        Vec3::new(0.0, 1.25, 0.45),
        Vec3::new(3.1, 1.45, 1.4),
    ];
    for (index, origin) in origins.into_iter().enumerate() {
        commands.spawn(moving_shape(&shapes, index, origin, 1.0, index as f32));
    }

    let floor_material = materials.add(Color::srgb_u8(32, 62, 80));
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(12.0, 0.18, 12.0))),
        MeshMaterial3d(floor_material),
        Transform::from_xyz(0.0, -0.09, -1.5),
    ));

    let grid_material = materials.add(StandardMaterial {
        base_color: Color::srgb_u8(41, 80, 101),
        unlit: true,
        ..default()
    });
    let grid_line = meshes.add(Cuboid::new(11.0, 0.008, 0.025));
    for offset in -5..=5 {
        let offset = offset as f32;
        commands.spawn((
            Mesh3d(grid_line.clone()),
            MeshMaterial3d(grid_material.clone()),
            Transform::from_xyz(0.0, 0.006, -1.5 + offset),
        ));
        commands.spawn((
            Mesh3d(grid_line.clone()),
            MeshMaterial3d(grid_material.clone()),
            Transform::from_xyz(offset, 0.006, -1.5)
                .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
        ));
    }

    commands.insert_resource(shapes);
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb_u8(177, 211, 255),
        brightness: 260.0,
        ..default()
    });
    commands.spawn((
        DirectionalLight {
            illuminance: 7_500.0,
            ..default()
        },
        Transform::from_xyz(-4.0, 8.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn moving_shape(
    shapes: &Shapes,
    index: usize,
    origin: Vec3,
    scale: f32,
    phase: f32,
) -> impl Bundle {
    let (mesh, material) = &shapes.0[index];
    (
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material.clone()),
        Transform::from_translation(origin).with_scale(Vec3::splat(scale)),
        Motion {
            origin,
            phase,
            speed: 0.7 + index as f32 * 0.25,
            amplitude: 0.3 * scale,
        },
    )
}

fn update_load(
    mut commands: Commands,
    settings: Res<Settings>,
    shapes: Res<Shapes>,
    stress_objects: Query<Entity, With<StressObject>>,
) {
    match settings.load {
        Load::Stress if stress_objects.is_empty() => {
            for row in 0..STRESS_ROWS {
                for column in 0..STRESS_COLUMNS {
                    let index = row * STRESS_COLUMNS + column;
                    let origin = Vec3::new(column as f32 - 4.5, 0.5, -0.7 - row as f32 * 1.1);
                    commands.spawn((
                        moving_shape(&shapes, index % BASE_OBJECTS, origin, 0.33, index as f32),
                        StressObject,
                    ));
                }
            }
        }
        Load::Basic => {
            for entity in &stress_objects {
                commands.entity(entity).despawn();
            }
        }
        Load::Stress => {}
    }
}

fn animate(
    time: Res<Time>,
    settings: Res<Settings>,
    mut elapsed: Local<f32>,
    mut objects: Query<(&Motion, &mut Transform)>,
) {
    if !settings.paused {
        *elapsed += time.delta_secs();
    }
    for (motion, mut transform) in &mut objects {
        let angle = *elapsed * motion.speed + motion.phase;
        transform.translation = motion.origin + Vec3::Y * (angle * 1.7).sin() * motion.amplitude;
        transform.rotation = Quat::from_euler(EulerRot::YXZ, angle, 0.55 + angle.sin() * 0.35, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    #[test]
    fn scene_switches_load_and_preserves_motion_during_pause() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                100,
            )));
        register(&mut app);

        app.update();
        let (base_count, initial) = scene_state(app.world_mut());
        assert_eq!(base_count, Load::Basic.object_count());
        app.update();
        let (_, moving) = scene_state(app.world_mut());
        assert_ne!(moving, initial);

        *app.world_mut().resource_mut::<Settings>() = Settings {
            load: Load::Stress,
            paused: true,
        };
        app.update();
        let (stress_count, paused) = scene_state(app.world_mut());
        assert_eq!(stress_count, Load::Stress.object_count());
        assert_eq!(paused, moving);

        *app.world_mut().resource_mut::<Settings>() = Settings::default();
        app.update();
        let (base_count, resumed) = scene_state(app.world_mut());
        assert_eq!(base_count, Load::Basic.object_count());
        assert_ne!(resumed, paused);
    }

    fn scene_state(world: &mut World) -> (usize, Transform) {
        let mut objects = world.query::<(&Motion, &Transform)>();
        let count = objects.iter(world).count();
        let cube = objects
            .iter(world)
            .find(|(motion, _)| motion.origin.x == -3.1)
            .expect("на площадке должен быть большой куб");
        (count, *cube.1)
    }
}
