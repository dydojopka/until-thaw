use std::collections::HashMap;

use bevy::{
    asset::{LoadState, RecursiveDependencyLoadState},
    camera::visibility::RenderLayers,
    ecs::system::SystemParam,
    gltf::{GltfAssetLabel, GltfLoaderSettings},
    image::ImageSamplerDescriptor,
    prelude::*,
    transform::helper::TransformHelper,
    world_serialization::{WorldAsset, WorldInstanceReady},
};

use crate::{inventory::Item, menu, render::View, ship};

pub const MENU_LAYER: usize = 1;

#[derive(Clone, Copy, Component, PartialEq, Eq)]
pub enum Source {
    Menu,
    Ship,
    Location,
    Inventory,
}

impl Source {
    pub fn layer(self) -> usize {
        match self {
            Self::Menu => MENU_LAYER,
            Self::Ship => 2,
            Self::Location => 3,
            Self::Inventory => 4,
        }
    }
}

#[derive(Resource)]
pub struct LocationAsset(pub String);

pub struct Shot {
    pub camera: Transform,
    pub projection: PerspectiveProjection,
}

#[derive(Component)]
pub struct RackScene {
    pub disk: Entity,
    pub approach: Vec3,
}

#[derive(Component, Default)]
pub struct EquipmentShots {
    rack: Option<Shot>,
    computer: Option<Shot>,
}

impl EquipmentShots {
    pub fn get(&self, equipment: ship::Equipment) -> Option<&Shot> {
        match equipment {
            ship::Equipment::Rack => self.rack.as_ref(),
            ship::Equipment::Computer => self.computer.as_ref(),
        }
    }
}

#[derive(Component)]
pub struct StorageScene {
    pub lid: Entity,
    pub lid_closed: Quat,
    pub lid_open: Quat,
    pub fov: f32,
}

#[derive(Component)]
pub struct DiskModelReady;

#[derive(Component)]
pub struct DoorPanel {
    pub scene: Entity,
    pub door: String,
    pub closed: Vec3,
    pub open: Vec3,
}

#[derive(Component)]
pub struct InspectionPivot {
    pub item: Item,
    pub offset: Vec3,
}

#[derive(Component)]
pub enum Scene {
    Loading,
    Ready {
        overview: Shot,
        interior: Option<Box<ship::Interior>>,
    },
    Unavailable,
}

impl Scene {
    pub fn interior(&self) -> Option<&ship::Interior> {
        match self {
            Self::Ready { interior, .. } => interior.as_deref(),
            _ => None,
        }
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, (load, check_load));
}

fn load(
    mut commands: Commands,
    server: Res<AssetServer>,
    view: Res<View>,
    roots: Query<&Source>,
    location: Option<Res<LocationAsset>>,
) {
    if !view.is_changed() {
        return;
    }
    let Some(source) = view.source() else {
        return;
    };
    if roots.iter().any(|root| *root == source) {
        return;
    }
    let path = match source {
        Source::Menu => "models/menu.glb".to_owned(),
        Source::Ship => "models/ship.glb".to_owned(),
        Source::Inventory => "models/inventory.glb".to_owned(),
        Source::Location => {
            let Some(location) = location else {
                commands.spawn((source, Scene::Unavailable));
                return;
            };
            format!("models/locations/{}.glb", location.0)
        }
    };
    let handle = load_model(&server, path);
    commands
        .spawn((source, Scene::Loading, WorldAssetRoot(handle)))
        .observe(prepare);
}

fn load_model(
    server: &AssetServer,
    path: impl Into<bevy::asset::AssetPath<'static>>,
) -> Handle<WorldAsset> {
    server
        .load_builder()
        .with_settings(|settings: &mut GltfLoaderSettings| {
            settings.default_sampler = Some(ImageSamplerDescriptor::nearest());
            settings.override_sampler = true;
        })
        .load(GltfAssetLabel::Scene(0).from_asset(path))
}

fn check_load(server: Res<AssetServer>, mut roots: Query<(&WorldAssetRoot, &mut Scene)>) {
    for (root, mut scene) in &mut roots {
        if matches!(*scene, Scene::Loading)
            && (matches!(server.load_state(root.0.id()), LoadState::Failed(_))
                || matches!(
                    server.get_recursive_dependency_load_state(root.0.id()),
                    Some(RecursiveDependencyLoadState::Failed(_))
                ))
        {
            *scene = Scene::Unavailable;
        }
    }
}

#[derive(SystemParam)]
struct SceneNodes<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    names: Query<'w, 's, &'static Name>,
    locals: Query<'w, 's, &'static Transform>,
    transforms: TransformHelper<'w, 's>,
}

fn prepare(
    event: On<WorldInstanceReady>,
    mut commands: Commands,
    nodes: SceneNodes,
    server: Res<AssetServer>,
    mut cameras: Query<(&mut Camera, &Projection)>,
    mut scenes: Query<(&Source, &mut Scene)>,
) {
    let Ok((source, mut scene)) = scenes.get_mut(event.entity) else {
        return;
    };
    let (camera_name, anchor_name) = match *source {
        Source::Menu => ("MenuCamera", "FireOrigin"),
        Source::Ship => ("ShipCamera", "ShipRoot"),
        Source::Location => ("PlayerCamera", "LocationRoot"),
        Source::Inventory => ("InventoryCamera", "InventoryRoot"),
    };
    let mut overview = None;
    let mut player_camera = None;
    let mut anchor = None;
    let mut equipment_shots = EquipmentShots::default();
    let mut disk_seat = None;
    let mut storage_lid = None;
    let mut storage_lid_open = None;
    let mut storage_fov = None;
    for entity in nodes.children.iter_descendants(event.entity) {
        commands
            .entity(entity)
            .insert(RenderLayers::layer(source.layer()));
        let name = nodes
            .names
            .get(entity)
            .map(Name::as_str)
            .unwrap_or_default();
        if name == anchor_name {
            anchor = Some(entity);
        }
        if *source == Source::Ship {
            match name {
                "CassetteInsert" => disk_seat = Some(entity),
                "CargoChestLid" => {
                    storage_lid = nodes
                        .locals
                        .get(entity)
                        .ok()
                        .map(|pose| (entity, pose.rotation));
                }
                "CargoChestLidOpen" => {
                    storage_lid_open = nodes.locals.get(entity).ok().map(|pose| pose.rotation);
                }
                _ => {}
            }
        }
        if let Ok((mut camera, projection)) = cameras.get_mut(entity) {
            // Камеры из GLB задают ракурс камеры с выводом в текстуру.
            camera.is_active = false;
            if let Projection::Perspective(projection) = projection
                && let Ok(global) = nodes.transforms.compute_global_transform(entity)
            {
                if name == camera_name {
                    overview = Some((
                        entity,
                        Shot {
                            camera: global.compute_transform(),
                            projection: projection.clone(),
                        },
                    ));
                }
                if name == "PlayerCamera" {
                    player_camera = Some((global, projection.clone()));
                }
                if *source == Source::Ship {
                    let shot = match name {
                        "CassetteDetailCamera" => Some(&mut equipment_shots.rack),
                        "CommunicationsComputerCamera" => Some(&mut equipment_shots.computer),
                        "RoomView_Storage" => {
                            storage_fov = Some(projection.fov);
                            None
                        }
                        _ => None,
                    };
                    if let Some(shot) = shot {
                        *shot = Some(Shot {
                            camera: global.compute_transform(),
                            projection: projection.clone(),
                        });
                    }
                }
            }
        }
    }

    let (Some((camera_node, overview)), Some(anchor)) = (overview, anchor) else {
        *scene = Scene::Unavailable;
        return;
    };
    if *source == Source::Inventory && !prepare_inspection(&mut commands, &nodes, &server, anchor) {
        *scene = Scene::Unavailable;
        return;
    }
    if matches!(*source, Source::Menu) {
        commands.run_system_cached_with(
            menu::prepare,
            menu::WeatherPlacement {
                root: event.entity,
                camera: camera_node,
                fire: anchor,
                fov: overview.projection.fov,
            },
        );
    }
    let interior = player_camera
        .filter(|_| matches!(*source, Source::Ship | Source::Location))
        .and_then(|(camera, projection)| build_interior(&nodes, anchor, camera, projection));
    if interior.is_some() {
        prepare_doors(&mut commands, &nodes, anchor, event.entity);
    }
    if let (Some((lid, lid_closed)), Some(lid_open), Some(fov)) =
        (storage_lid, storage_lid_open, storage_fov)
    {
        commands.entity(event.entity).insert(StorageScene {
            lid,
            lid_closed,
            lid_open,
            fov,
        });
    }
    if let (Some(_), Some(seat)) = (equipment_shots.rack.as_ref(), disk_seat)
        && let Some(approach) = nodes
            .children
            .get(seat)
            .ok()
            .into_iter()
            .flatten()
            .find_map(|entity| {
                (nodes.names.get(*entity).ok()?.as_str() == "CassetteApproach")
                    .then(|| nodes.locals.get(*entity).ok().map(|pose| pose.translation))
                    .flatten()
            })
    {
        let disk = spawn_disk(&mut commands, &server, *source, seat, Visibility::Hidden);
        commands
            .entity(event.entity)
            .insert(RackScene { disk, approach });
    }
    if *source == Source::Ship {
        commands.entity(event.entity).insert(equipment_shots);
    }
    *scene = Scene::Ready {
        overview,
        interior: interior.map(Box::new),
    };
}

fn spawn_disk(
    commands: &mut Commands,
    server: &AssetServer,
    source: Source,
    parent: Entity,
    visibility: Visibility,
) -> Entity {
    commands
        .spawn((
            Name::new("SampleDisk"),
            ChildOf(parent),
            RenderLayers::layer(source.layer()),
            Transform::IDENTITY,
            visibility,
            WorldAssetRoot(load_model(server, "models/sample-disk.glb")),
        ))
        .observe(prepare_disk)
        .id()
}

fn prepare_disk(
    event: On<WorldInstanceReady>,
    mut commands: Commands,
    layers: Query<&RenderLayers>,
    children: Query<&Children>,
) {
    if let Ok(layer) = layers.get(event.entity) {
        for entity in children.iter_descendants(event.entity) {
            commands.entity(entity).insert(layer.clone());
        }
        commands.entity(event.entity).insert(DiskModelReady);
    }
}

fn prepare_inspection(
    commands: &mut Commands,
    nodes: &SceneNodes,
    server: &AssetServer,
    anchor: Entity,
) -> bool {
    let Ok(origin) = nodes.transforms.compute_global_transform(anchor) else {
        return false;
    };
    let mut found = 0;
    for entity in nodes.children.iter_descendants(anchor) {
        let Ok(name) = nodes.names.get(entity) else {
            continue;
        };
        let Some(item) = Item::ALL
            .into_iter()
            .find(|item| item.pivot_name() == name.as_str())
        else {
            continue;
        };
        let Ok(global) = nodes.transforms.compute_global_transform(entity) else {
            continue;
        };
        commands.entity(entity).insert((
            InspectionPivot {
                item,
                offset: global.translation() - origin.translation(),
            },
            Visibility::Hidden,
        ));
        if item == Item::SampleDisk {
            spawn_disk(
                commands,
                server,
                Source::Inventory,
                entity,
                Visibility::Inherited,
            );
        }
        found += 1;
    }
    found == Item::ALL.len()
}

fn build_interior(
    nodes: &SceneNodes,
    anchor: Entity,
    camera: GlobalTransform,
    projection: PerspectiveProjection,
) -> Option<ship::Interior> {
    let root = nodes.transforms.compute_global_transform(anchor).ok()?;
    let markers = nodes
        .children
        .iter_descendants(anchor)
        .filter_map(|entity| {
            let name = nodes.names.get(entity).ok()?.as_str();
            if !name.starts_with("Position_")
                && !name.starts_with("Door_")
                && !name.starts_with("Passage_")
                && !name.starts_with("RoomView_")
            {
                return None;
            }
            let global = nodes.transforms.compute_global_transform(entity).ok()?;
            Some((name.to_owned(), global.reparented_to(&root)))
        });
    ship::Interior::new(
        root.compute_transform(),
        camera.reparented_to(&root),
        projection,
        markers,
    )
}

fn prepare_doors(commands: &mut Commands, nodes: &SceneNodes, anchor: Entity, scene: Entity) {
    let mut panels = Vec::new();
    let mut open_positions = HashMap::new();
    for entity in nodes.children.iter_descendants(anchor) {
        let (Ok(name), Ok(transform)) = (nodes.names.get(entity), nodes.locals.get(entity)) else {
            continue;
        };
        if let Some(panel) = name.as_str().strip_prefix("DoorPanel_") {
            panels.push((panel, entity, transform.translation));
        } else if let Some(panel) = name.as_str().strip_prefix("DoorOpen_") {
            open_positions.insert(panel, transform.translation);
        }
    }
    for (panel, entity, closed) in panels {
        if let (Some((door, _)), Some(&open)) = (panel.rsplit_once('_'), open_positions.get(panel))
        {
            commands.entity(entity).insert(DoorPanel {
                scene,
                door: door.to_owned(),
                closed,
                open,
            });
        }
    }
}
