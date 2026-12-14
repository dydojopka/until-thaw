use bevy::{
    app::TerminalCtrlCHandlerPlugin,
    camera::{ClearColorConfig, RenderTarget, visibility::RenderLayers},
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
    blender_scene::{
        self, DiskModelReady, DoorPanel, EquipmentShots, InspectionPivot, LANDED_HULL_LAYER,
        LocationAsset, RackScene, RadarSurface, Scene, Source, StorageScene, SurveyArea,
    },
    inventory::{Inventory, Item},
    menu,
    rack::{Choice, Rack},
    scene::{self, Settings},
    ship::{
        self, Equipment,
        airlock::{AirlockTransition, OUTER_DOOR},
    },
    storage::{self, Storage},
    storm,
};

// 256 RGBA-пикселей образуют строку, кратную 256 байтам для копирования wgpu.
pub const WIDTH: usize = 256;
pub const HEIGHT: usize = 144;
const FRAME_BYTES: usize = WIDTH * HEIGHT * 4;
const CLOSE_UP_TIME: Duration = Duration::from_millis(700);

#[derive(Resource, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Menu,
    Stage,
    Ship,
    CloseUp(Equipment),
    ShipPreview,
    Location,
    Inventory(Option<Item>),
}

impl View {
    pub fn crosses_airlock(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Ship, Self::Location) | (Self::Location, Self::Ship)
        )
    }

    pub fn close_up_transition(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Ship, Self::CloseUp(_)) | (Self::CloseUp(_), Self::Ship)
        )
    }

    pub fn source(self) -> Option<Source> {
        match self {
            Self::Menu => Some(Source::Menu),
            Self::Ship | Self::CloseUp(_) | Self::ShipPreview => Some(Source::Ship),
            Self::Location => Some(Source::Location),
            Self::Inventory(Some(_)) => Some(Source::Inventory),
            Self::Stage | Self::Inventory(None) => None,
        }
    }
}

#[derive(Resource, Default)]
struct FrameInbox {
    view: Option<View>,
    request: Option<Entity>,
    latest: Option<Vec<u8>>,
    received: u64,
    scene_unavailable: bool,
}

#[derive(Resource, Default)]
struct LocationPlayer(Option<LocationSession>);

struct LocationSession {
    scene: Entity,
    crossing: Option<AirlockTransition>,
    movement: ship::Movement,
    pose: Transform,
    inventory: Inventory,
    rack: Rack,
    focus: CameraFocus,
    storage: Storage,
    radar_waypoint: Option<IVec2>,
}

#[derive(Clone, Copy)]
pub struct RadarView<'a> {
    pub terrain: &'a ship::Interior,
    pub origin: IVec2,
    pub survey: Option<&'a SurveyArea>,
    pub waypoint: Option<IVec2>,
}

#[derive(Default)]
struct CameraFocus {
    equipment: Option<Equipment>,
    elapsed: Duration,
}

impl CameraFocus {
    fn moving(&self, view: View) -> bool {
        match view {
            View::Ship => !self.elapsed.is_zero(),
            View::CloseUp(_) => self.elapsed < CLOSE_UP_TIME,
            _ => false,
        }
    }

    fn advance(&mut self, view: View, delta: Duration) -> Option<(Equipment, f32)> {
        if !self.moving(view) {
            return None;
        }
        let equipment = if let View::CloseUp(equipment) = view {
            self.equipment = Some(equipment);
            self.elapsed = self.elapsed.saturating_add(delta).min(CLOSE_UP_TIME);
            equipment
        } else {
            let equipment = self.equipment?;
            self.elapsed = self.elapsed.saturating_sub(delta);
            equipment
        };
        Some((
            equipment,
            ship::ease(self.elapsed.div_duration_f32(CLOSE_UP_TIME)),
        ))
    }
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
        .add_systems(
            Update,
            (
                switch_view,
                advance_location,
                animate_airlock_effects,
                storm::animate,
                advance_close_up,
                advance_rack,
                advance_storage,
                advance_inspection,
            )
                .chain(),
        );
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
        let world = self.app.world_mut();
        world.resource_mut::<View>().set_if_neq(view);
        if !matches!(
            view,
            View::Ship | View::CloseUp(_) | View::Location | View::Inventory(_)
        ) {
            world.resource_mut::<LocationPlayer>().0 = None;
        }
    }

    pub fn update(&mut self, settings: Settings, delta: Duration) -> Option<Vec<u8>> {
        let world = self.app.world_mut();
        world.resource_mut::<Settings>().set_if_neq(settings);
        let session_ready = world.resource::<FrameInbox>().view == Some(View::Location);
        if !settings.paused
            && *world.resource::<View>() == View::Location
            && let Some(session) = &mut world.resource_mut::<LocationPlayer>().0
            && session.crossing.is_none()
            && session_ready
        {
            session.inventory.drain_battery(delta);
        }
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
        if session.crossing.is_some()
            || world.get::<Source>(session.scene).copied() != world.resource::<View>().source()
        {
            return None;
        }
        let interior = world.get::<Scene>(session.scene)?.interior()?;
        Some((interior, &session.movement))
    }

    pub fn radar_map(&self) -> Option<RadarView<'_>> {
        let world = self.app.world();
        let surface = world.get_resource::<RadarSurface>()?;
        Some(RadarView {
            terrain: world.get::<Scene>(surface.scene)?.interior()?,
            origin: surface.origin,
            survey: surface.survey.as_ref(),
            waypoint: self.radar_waypoint(),
        })
    }

    pub fn radar_waypoint(&self) -> Option<IVec2> {
        let session = self.app.world().resource::<LocationPlayer>().0.as_ref()?;
        session.radar_waypoint
    }

    pub fn set_radar_waypoint(&mut self, cell: IVec2) {
        if let Some(session) = &mut self.app.world_mut().resource_mut::<LocationPlayer>().0 {
            session.radar_waypoint = Some(cell);
        }
    }

    pub fn inventory(&self) -> Option<&Inventory> {
        let session = self.app.world().resource::<LocationPlayer>().0.as_ref()?;
        Some(&session.inventory)
    }

    pub fn use_battery(&mut self, slot: usize) {
        if let Some(session) = &mut self.app.world_mut().resource_mut::<LocationPlayer>().0 {
            session.inventory.use_battery(slot);
        }
    }

    pub fn equipment_choices(&self) -> impl Iterator<Item = Equipment> + '_ {
        [Equipment::Rack, Equipment::Computer]
            .into_iter()
            .filter(|&equipment| self.can_open_equipment(equipment))
    }

    pub fn can_open_equipment(&self, equipment: Equipment) -> bool {
        let world = self.app.world();
        let Some(session) = &world.resource::<LocationPlayer>().0 else {
            return false;
        };
        *world.resource::<View>() == View::Ship
            && !session.focus.moving(View::Ship)
            && self
                .location_view()
                .and_then(|(interior, movement)| movement.fixed_room(interior))
                == Some(equipment.room())
            && world
                .get::<EquipmentShots>(session.scene)
                .and_then(|shots| shots.get(equipment))
                .is_some()
            && (equipment != Equipment::Rack
                || world
                    .get::<RackScene>(session.scene)
                    .is_some_and(|rack| world.get::<DiskModelReady>(rack.disk).is_some()))
            && (equipment != Equipment::Radar || self.radar_map().is_some())
    }

    pub fn close_up_moving(&self) -> bool {
        let world = self.app.world();
        world
            .resource::<LocationPlayer>()
            .0
            .as_ref()
            .is_some_and(|session| session.focus.moving(*world.resource::<View>()))
    }

    pub fn rack(&self) -> Option<(&Rack, &Inventory)> {
        let session = self.app.world().resource::<LocationPlayer>().0.as_ref()?;
        Some((&session.rack, &session.inventory))
    }

    pub fn choose_rack(&mut self, choice: Choice) {
        if !self.close_up_moving()
            && let Some(session) = &mut self.app.world_mut().resource_mut::<LocationPlayer>().0
        {
            session.rack.choose(&mut session.inventory, choice);
        }
    }

    pub fn storage(&self) -> Option<&Storage> {
        let session = self.app.world().resource::<LocationPlayer>().0.as_ref()?;
        Some(&session.storage)
    }

    pub fn can_open_storage(&self) -> bool {
        let world = self.app.world();
        let Some(session) = &world.resource::<LocationPlayer>().0 else {
            return false;
        };
        *world.resource::<View>() == View::Ship
            && session.storage.is_closed()
            && self
                .location_view()
                .and_then(|(interior, movement)| movement.fixed_room(interior))
                == Some(storage::ROOM_NAME)
            && world.get::<StorageScene>(session.scene).is_some()
    }

    pub fn open_storage(&mut self) {
        if self.can_open_storage()
            && let Some(session) = &mut self.app.world_mut().resource_mut::<LocationPlayer>().0
        {
            session.movement.hold_position();
            session.storage.open();
        }
    }

    pub fn close_storage(&mut self) {
        if let Some(session) = &mut self.app.world_mut().resource_mut::<LocationPlayer>().0 {
            session.storage.close();
        }
    }

    pub fn store_item(&mut self, slot: usize) {
        if let Some(session) = &mut self.app.world_mut().resource_mut::<LocationPlayer>().0 {
            session.storage.store(&mut session.inventory, slot);
        }
    }

    pub fn withdraw_item(&mut self, index: usize) -> Option<usize> {
        let mut player = self.app.world_mut().resource_mut::<LocationPlayer>();
        let session = player.0.as_mut()?;
        session.storage.withdraw(&mut session.inventory, index)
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
    scenes: Query<(Entity, &Source, Ref<Scene>, Option<&EquipmentShots>)>,
    target: Res<CaptureTarget>,
    mut inbox: ResMut<FrameInbox>,
    mut player: ResMut<LocationPlayer>,
    pivots: Query<&InspectionPivot>,
) {
    let source = view.source();
    let scene = scenes.iter().find_map(|(entity, kind, scene, shots)| {
        (Some(*kind) == source).then_some((entity, scene, shots))
    });
    let scene_updated = scene
        .as_ref()
        .is_some_and(|(_, scene, _)| scene.is_changed());
    let surface = scenes.iter().find_map(|(_, kind, scene, _)| {
        if *kind == Source::Location
            && let Scene::Ready {
                blizzard, landing, ..
            } = &*scene
        {
            Some((*blizzard, landing.is_some()))
        } else {
            None
        }
    });
    let on_surface = source == Some(Source::Location);
    let landing = surface.is_some_and(|(_, landing)| landing);
    let ship = scenes
        .iter()
        .find_map(|(_, kind, scene, _)| (*kind == Source::Ship).then_some(scene));
    // При прямом запуске поверхности ждём корабль до первого кадра у аппарели.
    if on_surface
        && landing
        && ship
            .as_ref()
            .is_none_or(|scene| matches!(**scene, Scene::Loading))
    {
        return;
    }
    let ship_updated =
        on_surface && landing && ship.as_ref().is_some_and(|scene| scene.is_changed());
    if !view.is_changed() && !scene_updated && !ship_updated {
        return;
    }
    if landing
        && inbox
            .view
            .is_some_and(|previous| previous.crosses_airlock(*view))
    {
        match scene.as_ref().map(|(entity, scene, _)| (*entity, &**scene)) {
            None | Some((_, Scene::Loading)) => return,
            Some((entity, destination)) => {
                if let Some(session) = &mut player.0
                    && let Ok((_, _, origin, _)) = scenes.get(session.scene)
                    && let (Some(from), Some(to)) = (origin.interior(), destination.interior())
                {
                    let boarding = *view == View::Ship;
                    let (ship, surface) = if boarding { (to, from) } else { (from, to) };
                    if let Some((crossing, arrival)) =
                        AirlockTransition::new(ship, surface, session.pose, boarding)
                    {
                        session.scene = entity;
                        session.movement = ship::Movement::new(arrival);
                        session.pose = to.camera(arrival);
                        session.crossing = Some(crossing);
                        inbox.view = Some(*view);
                        return;
                    }
                }
            }
        }
    }
    let previous_view = inbox.view.replace(*view);
    // Общий и крупный планы используют тот же слой корабля и непрерывный поток кадров.
    if !scene_updated && previous_view.is_some_and(|previous| previous.close_up_transition(*view)) {
        return;
    }

    inbox.scene_unavailable = false;
    let landed = landing
        && match source {
            Some(Source::Ship) => true,
            Some(Source::Location) => ship
                .as_deref()
                .is_some_and(|scene| matches!(scene, Scene::Ready { .. })),
            _ => false,
        };
    let blizzard = (on_surface || landed) && surface.is_some_and(|(blizzard, _)| blizzard);
    let shot = match (
        *view,
        scene.as_ref().map(|(entity, scene, _)| (*entity, &**scene)),
    ) {
        (View::Stage, _) => Some((
            Transform::from_xyz(0.6, 6.5, 12.0).looking_at(Vec3::new(0.0, 0.45, -1.6), Vec3::Y),
            PerspectiveProjection::default(),
        )),
        (View::Ship | View::Location, Some((entity, scene @ Scene::Ready { .. }))) => {
            match scene.interior() {
                Some(interior) => {
                    let session = player.0.get_or_insert_with(|| LocationSession {
                        scene: entity,
                        crossing: None,
                        movement: ship::Movement::new(interior.start),
                        pose: interior.camera(interior.start),
                        inventory: Inventory::default(),
                        rack: Rack::default(),
                        focus: CameraFocus::default(),
                        storage: Storage::default(),
                        radar_waypoint: None,
                    });
                    // Через шлюз переходит тот же робот со своим зарядом, грузом и состоянием корабля.
                    if session.scene != entity {
                        session.scene = entity;
                        session.movement = ship::Movement::new(interior.start);
                        session.pose = interior.camera(interior.start);
                    }
                    Some((session.pose, interior.projection.clone()))
                }
                None => {
                    player.0 = None;
                    inbox.scene_unavailable = true;
                    None
                }
            }
        }
        (View::CloseUp(equipment), _) => scene
            .and_then(|(_, _, shots)| shots?.get(equipment))
            .map(|shot| (shot.camera, shot.projection.clone())),
        (View::Inventory(Some(item)), Some((_, Scene::Ready { overview, .. }))) => {
            let pivot = pivots.iter().find(|pivot| pivot.item == item);
            inbox.scene_unavailable = pivot.is_none();
            pivot.map(|pivot| {
                let mut camera = overview.camera;
                camera.translation += pivot.offset;
                (camera, overview.projection.clone())
            })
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
    if blizzard && shot.is_some() {
        commands.entity(target.camera).insert(storm::fog());
    } else {
        commands.entity(target.camera).remove::<DistanceFog>();
    }
    commands.entity(target.camera).insert(Camera {
        is_active: shot.is_some(),
        clear_color: if matches!(*view, View::Inventory(_)) {
            ClearColorConfig::Custom(Color::BLACK)
        } else if blizzard {
            ClearColorConfig::Custom(storm::HAZE)
        } else {
            ClearColorConfig::Default
        },
        ..default()
    });
    let Some((transform, projection)) = shot else {
        return;
    };
    let layers = match source {
        Some(Source::Ship | Source::Location) if landed => {
            RenderLayers::layer(Source::Ship.layer()).with(Source::Location.layer())
        }
        Some(Source::Location) => {
            RenderLayers::layer(Source::Location.layer()).with(LANDED_HULL_LAYER)
        }
        Some(source) => RenderLayers::layer(source.layer()),
        None => RenderLayers::default(),
    };
    // У соединённых локаций одна цветопередача на всём пути.
    let tonemapping = if *view == View::Menu || (on_surface && blizzard && !landed) {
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
    view: Res<View>,
    mut player: ResMut<LocationPlayer>,
    time: Res<Time>,
    target: Res<CaptureTarget>,
    scenes: Query<(&Scene, Option<&StorageScene>)>,
    mut cameras: Query<(&mut Transform, &mut Projection), With<Camera3d>>,
    mut panels: Query<(&DoorPanel, &mut Transform), Without<Camera3d>>,
) {
    if matches!(*view, View::CloseUp(_) | View::Inventory(_)) {
        return;
    }
    if player
        .0
        .as_ref()
        .is_some_and(|session| session.focus.moving(*view))
    {
        return;
    }
    let mut active = None;
    if let Some(session) = &mut player.0
        && let Ok((scene, storage)) = scenes.get(session.scene)
        && let Some(interior) = scene.interior()
    {
        if let Some(crossing) = &mut session.crossing {
            let frame = crossing.advance(time.delta());
            if let Ok((mut camera, mut projection)) = cameras.get_mut(target.camera) {
                camera.set_if_neq(if frame.finished {
                    session.pose
                } else {
                    frame.pose
                });
                *projection = Projection::Perspective(frame.lens);
            }
            for (panel, mut transform) in &mut panels {
                if panel.door == OUTER_DOOR {
                    transform.translation = panel.closed.lerp(panel.open, crossing.opening);
                }
            }
            if frame.finished {
                session.crossing = None;
            }
            return;
        }
        if !session.inventory.has_power() {
            return;
        }
        if let Some(pose) = session.movement.advance(interior, time.delta()) {
            session.pose = pose;
        }
        if let Ok((mut camera, mut projection)) = cameras.get_mut(target.camera) {
            camera.set_if_neq(session.pose);
            if let Some(storage) = storage
                && let Projection::Perspective(lens) = &*projection
            {
                let blend = session
                    .movement
                    .room_view_weight(interior, storage::ROOM_NAME);
                let fov = interior.projection.fov.lerp(storage.fov, blend);
                if lens.fov != fov
                    && let Projection::Perspective(lens) = &mut *projection
                {
                    lens.fov = fov;
                }
            }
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

fn animate_airlock_effects(
    player: Res<LocationPlayer>,
    time: Res<Time>,
    mut lights: Query<&mut PointLight, With<blender_scene::AirlockEffect>>,
    signals: Query<&MeshMaterial3d<StandardMaterial>, With<blender_scene::AirlockEffect>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut mist: Query<(&storm::ThresholdMist, &mut Transform, &mut Visibility)>,
) {
    let crossing = player
        .0
        .as_ref()
        .and_then(|session| session.crossing.as_ref());
    let opening = crossing.map_or(0.0, |passage| passage.opening);
    for mut light in &mut lights {
        let intensity = 12_000.0 * opening;
        if light.intensity != intensity {
            light.intensity = intensity;
        }
    }
    let color = if crossing.is_some() {
        LinearRgba::rgb(0.02, 1.5, 0.68)
    } else {
        LinearRgba::rgb(1.4, 0.16, 0.01)
    };
    for signal in &signals {
        if materials.get(signal).is_some_and(|m| m.emissive != color)
            && let Some(mut material) = materials.get_mut(signal)
        {
            material.emissive = color;
            material.base_color = Color::BLACK;
        }
    }
    for (offset, mut pose, mut visible) in &mut mist {
        if opening <= 0.01 {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        }
        let t = (time.elapsed_secs() * 0.85 + offset.0).fract();
        let strength = opening * (t * std::f32::consts::PI).sin();
        pose.translation = Vec3::new(0.35 - t * 0.7, 0.11, -0.75 + t * 1.55);
        pose.scale = Vec3::new(1.25, 0.45, 1.0) * strength.max(0.001);
        visible.set_if_neq(Visibility::Inherited);
    }
}

fn advance_close_up(
    view: Res<View>,
    mut player: ResMut<LocationPlayer>,
    time: Res<Time>,
    target: Res<CaptureTarget>,
    scenes: Query<(&Scene, &EquipmentShots)>,
    mut cameras: Query<(&mut Transform, &mut Projection)>,
) {
    let Some(session) = &mut player.0 else {
        return;
    };
    let Some((equipment, progress)) = session.focus.advance(*view, time.delta()) else {
        return;
    };
    let Ok((scene, shots)) = scenes.get(session.scene) else {
        return;
    };
    let (Some(interior), Some(shot), Ok((mut pose, mut projection))) = (
        scene.interior(),
        shots.get(equipment),
        cameras.get_mut(target.camera),
    ) else {
        return;
    };
    pose.translation = session
        .pose
        .translation
        .lerp(shot.camera.translation, progress);
    pose.rotation = session.pose.rotation.slerp(shot.camera.rotation, progress);
    if let Projection::Perspective(lens) = &mut *projection {
        let from = &interior.projection;
        let to = &shot.projection;
        lens.fov = from.fov + (to.fov - from.fov) * progress;
        lens.near = from.near + (to.near - from.near) * progress;
        lens.far = from.far + (to.far - from.far) * progress;
    }
}

fn advance_rack(
    view: Res<View>,
    mut player: ResMut<LocationPlayer>,
    time: Res<Time>,
    racks: Query<(Entity, &RackScene)>,
    mut disks: Query<(&mut Transform, &mut Visibility), With<DiskModelReady>>,
) {
    if *view == View::CloseUp(Equipment::Rack)
        && let Some(session) = &mut player.0
    {
        session.rack.advance(&mut session.inventory, time.delta());
    }
    for (scene, rack) in &racks {
        let Ok((mut pose, mut visibility)) = disks.get_mut(rack.disk) else {
            continue;
        };
        let distance = player
            .0
            .as_ref()
            .filter(|session| session.scene == scene)
            .and_then(|session| session.rack.distance());
        if let Some(distance) = distance {
            *visibility = Visibility::Inherited;
            pose.translation = rack.approach * distance;
        } else {
            *visibility = Visibility::Hidden;
        }
    }
}

fn advance_storage(
    view: Res<View>,
    mut player: ResMut<LocationPlayer>,
    time: Res<Time>,
    rooms: Query<&StorageScene>,
    mut transforms: Query<&mut Transform>,
) {
    if *view == View::Ship
        && let Some(session) = &mut player.0
        && let Some(progress) = session.storage.advance(time.delta())
        && let Ok(room) = rooms.get(session.scene)
        && let Ok(mut transform) = transforms.get_mut(room.lid)
    {
        transform.rotation = room.lid_closed.slerp(room.lid_open, ship::ease(progress));
    }
}

fn advance_inspection(
    view: Res<View>,
    time: Res<Time>,
    mut pivots: Query<(&InspectionPivot, &mut Visibility, &mut Transform)>,
) {
    let View::Inventory(Some(item)) = *view else {
        return;
    };
    for (pivot, mut visibility, mut transform) in &mut pivots {
        if pivot.item == item {
            visibility.set_if_neq(Visibility::Inherited);
            let angle = time.delta_secs() * 0.8;
            if item == Item::SampleDisk {
                transform.rotate_y(angle);
            } else {
                transform.rotate_local_y(angle);
            }
        } else {
            visibility.set_if_neq(Visibility::Hidden);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_up_reverses_towards_the_room_with_the_same_equipment() {
        let mut focus = CameraFocus::default();
        let quarter = CLOSE_UP_TIME / 4;
        assert_eq!(focus.advance(View::Ship, quarter), None);
        for equipment in [Equipment::Rack, Equipment::Computer, Equipment::Radar] {
            let view = View::CloseUp(equipment);
            let approaching = focus.advance(view, quarter);
            assert!(approaching.is_some_and(|(target, progress)| {
                target == equipment && progress > 0.0 && progress < 0.25
            }));
            assert_eq!(focus.advance(View::Ship, quarter), Some((equipment, 0.0)));
            assert!(!focus.moving(View::Ship));

            assert_eq!(focus.advance(view, quarter), approaching);
            assert_eq!(focus.advance(view, CLOSE_UP_TIME), Some((equipment, 1.0)));
            assert!(!focus.moving(view));
            assert_eq!(focus.advance(View::Ship, quarter * 3), approaching);
            assert_eq!(focus.advance(View::Ship, quarter), Some((equipment, 0.0)));
            assert!(!focus.moving(View::Ship));
        }
    }
}
