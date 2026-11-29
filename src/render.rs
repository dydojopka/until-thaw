use bevy::{
    app::TerminalCtrlCHandlerPlugin,
    camera::{RenderTarget, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    prelude::*,
    render::{
        gpu_readback::{Readback, ReadbackComplete},
        pipelined_rendering::PipelinedRenderingPlugin,
        render_resource::{TextureFormat, TextureUsages},
    },
    time::TimeUpdateStrategy,
    window::ExitCondition,
};
use std::{path::Path, time::Duration};

use crate::{
    blender_scene::{self, DoorPanel, LocationAsset, Scene, Source},
    menu,
    scene::{self, Settings},
    ship,
};

// 256 RGBA-пикселей образуют строку, кратную 256 байтам для копирования wgpu.
pub const WIDTH: usize = 256;
pub const HEIGHT: usize = 144;
const FRAME_BYTES: usize = WIDTH * HEIGHT * 4;

#[derive(Resource, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Menu,
    Stage,
    Ship,
    ShipPreview,
    Location,
}

impl View {
    pub fn source(self) -> Option<Source> {
        match self {
            Self::Menu => Some(Source::Menu),
            Self::Ship | Self::ShipPreview => Some(Source::Ship),
            Self::Location => Some(Source::Location),
            Self::Stage => None,
        }
    }
}

#[derive(Resource, Default)]
struct FrameInbox {
    request: Option<Entity>,
    latest: Option<Vec<u8>>,
    received: u64,
    scene_unavailable: bool,
}

#[derive(Resource, Default)]
struct LocationPlayer(Option<LocationSession>);

struct LocationSession {
    scene: Entity,
    movement: ship::Movement,
}

#[derive(Resource)]
struct CaptureTarget {
    camera: Entity,
    image: Handle<Image>,
}

pub struct Renderer {
    app: App,
}

impl Renderer {
    pub fn new(view: View, assets: &Path) -> Self {
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: assets.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<PipelinedRenderingPlugin>()
                .disable::<TerminalCtrlCHandlerPlugin>(),
        )
        .insert_resource(ClearColor(Color::srgb_u8(10, 15, 24)))
        .insert_resource(view)
        .init_resource::<FrameInbox>()
        .init_resource::<LocationPlayer>()
        .add_systems(Startup, setup_target)
        .add_systems(Update, (switch_view, advance_location).chain());
        scene::register(&mut app);
        if view.source().is_some() {
            blender_scene::register(&mut app);
        }
        if view == View::Menu {
            menu::register(&mut app);
        }
        app.finish();
        app.cleanup();
        Self { app }
    }

    pub fn new_location(name: String, assets: &Path) -> Self {
        let mut renderer = Self::new(View::Location, assets);
        renderer.app.insert_resource(LocationAsset(name));
        renderer
    }

    pub fn set_view(&mut self, view: View) {
        self.app.world_mut().resource_mut::<View>().set_if_neq(view);
    }

    pub fn update(&mut self, settings: Settings, delta: Duration) -> Option<Vec<u8>> {
        let world = self.app.world_mut();
        world.resource_mut::<Settings>().set_if_neq(settings);
        *world.resource_mut::<TimeUpdateStrategy>() = TimeUpdateStrategy::ManualDuration(delta);
        self.app.update();
        self.app
            .world_mut()
            .resource_mut::<FrameInbox>()
            .latest
            .take()
    }

    pub fn frames_received(&self) -> u64 {
        self.app.world().resource::<FrameInbox>().received
    }

    pub fn scene_unavailable(&self) -> bool {
        self.app.world().resource::<FrameInbox>().scene_unavailable
    }

    pub fn location_action(&mut self, action: ship::Action) {
        let world = self.app.world_mut();
        if let Some(session) = &mut world.resource_mut::<LocationPlayer>().0 {
            session.movement.request(action);
        }
    }

    pub fn location_view(&self) -> Option<(&ship::Interior, &ship::Movement)> {
        let world = self.app.world();
        let session = world.resource::<LocationPlayer>().0.as_ref()?;
        let interior = world.get::<Scene>(session.scene)?.interior()?;
        Some((interior, &session.movement))
    }
}

fn setup_target(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let mut image = Image::new_target_texture(
        WIDTH as u32,
        HEIGHT as u32,
        TextureFormat::Rgba8UnormSrgb,
        None,
    );
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let image = images.add(image);
    let camera = commands
        .spawn((
            Camera3d::default(),
            Camera {
                is_active: false,
                ..default()
            },
            Msaa::Off,
            RenderTarget::Image(image.clone().into()),
        ))
        .id();
    commands.insert_resource(CaptureTarget { camera, image });
}

fn switch_view(
    mut commands: Commands,
    view: Res<View>,
    scenes: Query<(Entity, &Source, Ref<Scene>)>,
    target: Res<CaptureTarget>,
    mut inbox: ResMut<FrameInbox>,
    mut player: ResMut<LocationPlayer>,
) {
    let source = view.source();
    let scene = scenes
        .iter()
        .find_map(|(entity, kind, scene)| (Some(*kind) == source).then_some((entity, scene)));
    let scene_updated = scene.as_ref().is_some_and(|(_, scene)| scene.is_changed());
    if !view.is_changed() && !scene_updated {
        return;
    }

    player.0 = None;
    inbox.scene_unavailable = false;
    let shot = match (
        *view,
        scene.as_ref().map(|(entity, scene)| (*entity, &**scene)),
    ) {
        (View::Stage, _) => Some((
            Transform::from_xyz(0.6, 6.5, 12.0).looking_at(Vec3::new(0.0, 0.45, -1.6), Vec3::Y),
            PerspectiveProjection::default(),
        )),
        (View::Ship | View::Location, Some((entity, scene @ Scene::Ready { .. }))) => {
            match scene.interior() {
                Some(interior) => {
                    player.0 = Some(LocationSession {
                        scene: entity,
                        movement: ship::Movement::new(interior.start),
                    });
                    Some((interior.camera(interior.start), interior.projection.clone()))
                }
                None => {
                    inbox.scene_unavailable = true;
                    None
                }
            }
        }
        (_, Some((_, Scene::Ready { overview, .. }))) => {
            Some((overview.camera, overview.projection.clone()))
        }
        (_, Some((_, Scene::Unavailable))) => {
            inbox.scene_unavailable = true;
            None
        }
        (_, None | Some((_, Scene::Loading))) => None,
    };

    // Старые запросы могут завершиться после смены экрана.
    if let Some(previous) = inbox.request.take() {
        commands.entity(previous).despawn();
    }
    inbox.latest = None;
    commands.entity(target.camera).insert(Camera {
        is_active: shot.is_some(),
        ..default()
    });
    let Some((transform, projection)) = shot else {
        return;
    };
    let layers = source.map_or_else(RenderLayers::default, |source| {
        RenderLayers::layer(source.layer())
    });
    // Для этих режимов не нужны таблицы цветов Bevy.
    let tonemapping = if *view == View::Menu {
        Tonemapping::None
    } else {
        Tonemapping::ReinhardLuminance
    };
    commands.entity(target.camera).insert((
        transform,
        Projection::Perspective(projection),
        tonemapping,
        layers,
    ));
    inbox.request = Some(
        commands
            .spawn(Readback::texture(target.image.clone()))
            .observe(receive_frame)
            .id(),
    );
}

fn advance_location(
    mut player: ResMut<LocationPlayer>,
    time: Res<Time>,
    target: Res<CaptureTarget>,
    scenes: Query<&Scene>,
    mut cameras: Query<&mut Transform, With<Camera3d>>,
    mut panels: Query<(&DoorPanel, &mut Transform), Without<Camera3d>>,
) {
    let mut active = None;
    if let Some(session) = &mut player.0
        && let Some(interior) = scenes.get(session.scene).ok().and_then(Scene::interior)
    {
        if let Some(pose) = session.movement.advance(interior, time.delta())
            && let Ok(mut camera) = cameras.get_mut(target.camera)
        {
            *camera = pose;
        }
        active = session
            .movement
            .door_animation(interior)
            .map(|(door, progress)| (session.scene, door, progress));
    }
    for (panel, mut transform) in &mut panels {
        let progress = active
            .filter(|(scene, door, _)| *scene == panel.scene && *door == panel.door)
            .map_or(0.0, |(_, _, progress)| progress);
        let translation = panel.closed.lerp(panel.open, progress);
        if transform.translation != translation {
            transform.translation = translation;
        }
    }
}

fn receive_frame(mut event: On<ReadbackComplete>, mut inbox: ResMut<FrameInbox>) {
    let event = event.event_mut();
    if inbox.request == Some(event.entity) && event.data.len() == FRAME_BYTES {
        inbox.latest = Some(std::mem::take(&mut event.data));
        inbox.received += 1;
    }
}
