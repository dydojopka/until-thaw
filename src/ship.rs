use std::{collections::HashMap, f32::consts::FRAC_PI_2, time::Duration};

use bevy::prelude::*;

pub mod airlock;

pub const COMMUNICATIONS_ROOM: &str = "Communications";
pub const FLIGHT_DECK_ROOM: &str = "FlightDeck";

pub const CELL_SIZE: f32 = 2.4;
const MARKER_TOLERANCE: f32 = 0.05;
const MAX_SURFACE_RISE: f32 = 0.9;
const STEP_DURATION: Duration = Duration::from_millis(280);
const TURN_DURATION: Duration = Duration::from_millis(180);
const DOOR_DURATION: Duration = Duration::from_millis(180);
const LOOK_STEP_DEGREES: f32 = 15.0;
const LOOK_SPEED_DEGREES: f32 = 150.0;
const LOOK_LIMIT_DEGREES: Vec2 = Vec2::new(45.0, 30.0);
// В координатах палубы вторая компонента клетки соответствует оси Z Bevy.
const DIRECTIONS: [IVec2; 4] = [IVec2::NEG_Y, IVec2::X, IVec2::Y, IVec2::NEG_X];

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Forward,
    Backward,
    TurnLeft,
    TurnRight,
    Interact,
    Look(LookDirection),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Equipment {
    Rack,
    Computer,
    Radar,
}

impl Equipment {
    pub fn room(self) -> &'static str {
        match self {
            Self::Rack | Self::Computer => COMMUNICATIONS_ROOM,
            Self::Radar => FLIGHT_DECK_ROOM,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookDirection {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy)]
pub struct Player {
    cell: IVec2,
    facing: usize,
}

impl Player {
    pub fn cell(self) -> IVec2 {
        self.cell
    }

    pub fn direction(self) -> IVec2 {
        DIRECTIONS[self.facing]
    }
}

struct Transition {
    target: Player,
    elapsed: Duration,
    duration: Duration,
    door: Option<usize>,
}

impl Transition {
    fn progress(&self) -> f32 {
        let (elapsed, duration) = if self.door.is_some() {
            (self.elapsed.saturating_sub(DOOR_DURATION), STEP_DURATION)
        } else {
            (self.elapsed, self.duration)
        };
        elapsed.div_duration_f32(duration).min(1.0)
    }
}

pub struct Movement {
    player: Player,
    transition: Option<Transition>,
    pending: Option<Action>,
    room_return: Option<(Player, usize)>,
    look_degrees: Vec2,
    look_target_degrees: Vec2,
}

impl Movement {
    pub fn new(player: Player) -> Self {
        Self {
            player,
            transition: None,
            pending: None,
            room_return: None,
            look_degrees: Vec2::ZERO,
            look_target_degrees: Vec2::ZERO,
        }
    }

    pub fn request(&mut self, action: Action) {
        if self
            .transition
            .as_ref()
            .is_some_and(|phase| phase.door.is_some())
        {
            return;
        }
        if let Action::Look(direction) = action {
            let offset = match direction {
                LookDirection::Up => Vec2::Y,
                LookDirection::Down => Vec2::NEG_Y,
                LookDirection::Left => Vec2::X,
                LookDirection::Right => Vec2::NEG_X,
            };
            self.look_target_degrees = (self.look_target_degrees + offset * LOOK_STEP_DEGREES)
                .clamp(-LOOK_LIMIT_DEGREES, LOOK_LIMIT_DEGREES);
            self.pending = None;
        } else {
            self.pending = Some(action);
        }
    }

    pub fn hold_position(&mut self) {
        self.pending = None;
        self.look_target_degrees = Vec2::ZERO;
    }

    pub fn fixed_room<'a>(&self, interior: &'a Interior) -> Option<&'a str> {
        if self.transition.is_some() {
            return None;
        }
        let cell = &interior.cells[&self.player.cell];
        cell.view.map(|_| cell.room.as_str())
    }

    pub fn can_board(&self, interior: &Interior) -> bool {
        self.transition.is_none() && interior.boarding == Some(self.player.cell)
    }

    pub fn room_view_weight(&self, interior: &Interior, room: &str) -> f32 {
        let weight =
            |player: Player| f32::from(u8::from(interior.cells[&player.cell].room == room));
        let from = weight(self.player);
        self.transition.as_ref().map_or(from, |transition| {
            from.lerp(weight(transition.target), ease(transition.progress()))
        })
    }

    pub fn door_animation<'a>(&self, interior: &'a Interior) -> Option<(&'a str, f32)> {
        let phase = self.transition.as_ref()?;
        let door = interior.passages[phase.door?].door.as_deref()?;
        let remaining = phase.duration.saturating_sub(phase.elapsed);
        let time = phase.elapsed.min(remaining);
        Some((door, ease(time.div_duration_f32(DOOR_DURATION).min(1.0))))
    }

    pub fn map_position(&self) -> Player {
        self.transition
            .as_ref()
            .filter(|transition| transition.progress() >= 0.5)
            .map_or(self.player, |transition| transition.target)
    }

    pub fn advance(&mut self, interior: &Interior, delta: Duration) -> Option<Transform> {
        let mut pose = None;
        if let Some(transition) = &mut self.transition {
            transition.elapsed += delta;
            let target = interior.camera(transition.target);
            if transition.elapsed >= transition.duration {
                self.player = transition.target;
                self.transition = None;
                pose = Some(target);
            } else {
                let from = interior.camera(self.player);
                let eased = ease(transition.progress());
                pose = Some(
                    Transform::from_translation(from.translation.lerp(target.translation, eased))
                        .with_rotation(from.rotation.slerp(target.rotation, eased)),
                );
            }
        }
        if self.transition.is_none()
            && let Some(action) = self.pending.take()
        {
            self.look_target_degrees = Vec2::ZERO;
            match action {
                Action::Interact => {
                    let passage = self
                        .room_return
                        .take()
                        .or_else(|| interior.passage(self.player));
                    if let Some((target, passage)) = passage {
                        if self.fixed_room(interior).is_none()
                            && interior.cells[&target.cell].view.is_some()
                        {
                            self.room_return = Some((self.player, passage));
                        }
                        let door = interior.passages[passage].door.as_ref().map(|_| passage);
                        self.transition = Some(Transition {
                            target,
                            elapsed: Duration::ZERO,
                            duration: if door.is_some() {
                                STEP_DURATION + 2 * DOOR_DURATION
                            } else {
                                STEP_DURATION
                            },
                            door,
                        });
                    }
                }
                action => {
                    if let Some(target) = interior.apply(self.player, action) {
                        self.transition = Some(Transition {
                            target,
                            elapsed: Duration::ZERO,
                            duration: if target.cell == self.player.cell {
                                TURN_DURATION
                            } else {
                                STEP_DURATION
                            },
                            door: None,
                        });
                    }
                }
            }
        }

        let look = self.look_degrees.move_towards(
            self.look_target_degrees,
            LOOK_SPEED_DEGREES * delta.as_secs_f32(),
        );
        if pose.is_none() && look == self.look_degrees {
            return None;
        }
        self.look_degrees = look;
        let mut pose = pose.unwrap_or_else(|| interior.camera(self.player));
        if look != Vec2::ZERO {
            // Поворот идёт вокруг вертикали локации, наклон — вокруг правой оси камеры.
            let up = interior.root.rotation * Vec3::Y;
            pose.rotation = Quat::from_axis_angle(up, look.x.to_radians())
                * pose.rotation
                * Quat::from_rotation_x(look.y.to_radians());
        }
        Some(pose)
    }
}

pub(crate) fn ease(progress: f32) -> f32 {
    progress * progress * (3.0 - 2.0 * progress)
}

struct Cell {
    center: Vec3,
    room: String,
    view: Option<Transform>,
}

struct Passage {
    center: Vec3,
    door: Option<String>,
}

pub struct Interior {
    cells: HashMap<IVec2, Cell>,
    bounds: (IVec2, IVec2),
    boarding: Option<IVec2>,
    ramp: airlock::Ramp,
    passages: Vec<Passage>,
    root: Transform,
    eye_height: f32,
    pitch: f32,
    pub start: Player,
    pub projection: PerspectiveProjection,
}

impl Interior {
    pub fn new(
        root: Transform,
        camera: Transform,
        projection: PerspectiveProjection,
        markers: impl IntoIterator<Item = (String, Transform)>,
    ) -> Option<Self> {
        let mut cells = HashMap::new();
        let mut passages = Vec::new();
        let mut views = HashMap::new();
        let mut boarding = None;
        let mut ramp = airlock::Ramp::default();
        let mut minimum = IVec2::MAX;
        let mut maximum = IVec2::MIN;
        for (name, transform) in markers {
            let center = transform.translation;
            if let Some(position) = name.strip_prefix("Position_") {
                let (room, index) = position.rsplit_once('_')?;
                if room.is_empty() || index.is_empty() || !index.bytes().all(|b| b.is_ascii_digit())
                {
                    return None;
                }
                let coordinate = cell_at(center)?;
                let cell = Cell {
                    center,
                    room: room.to_owned(),
                    view: None,
                };
                if cells.insert(coordinate, cell).is_some() {
                    return None;
                }
                minimum = minimum.min(coordinate);
                maximum = maximum.max(coordinate);
            } else if name == "BoardingPoint" {
                boarding = Some(cell_at(center)?);
            } else if name == "RampHinge" {
                ramp.hinge = Some(center);
            } else if name == "RampFoot" {
                ramp.foot = Some(center);
            } else if let Some(name) = name.strip_prefix("Door_") {
                passages.push(Passage {
                    center,
                    door: Some(name.to_owned()),
                });
            } else if name.starts_with("Passage_") {
                passages.push(Passage { center, door: None });
            } else if let Some(room) = name.strip_prefix("RoomView_") {
                views.insert(room.to_owned(), transform);
            }
        }

        for cell in cells.values_mut() {
            cell.view = views.get(&cell.room).copied();
        }

        let cell = cell_at(camera.translation)?;
        let start = cells.get(&cell)?;
        let eye_height = camera.translation.y - start.center.y;
        let facing = heading(start.view.unwrap_or(camera));
        Some(Self {
            cells,
            bounds: (minimum, maximum),
            boarding,
            ramp,
            passages,
            root,
            eye_height,
            pitch: camera.forward().y.asin(),
            start: Player { cell, facing },
            projection,
        })
    }

    pub fn has_cell(&self, cell: IVec2) -> bool {
        self.cells.contains_key(&cell)
    }

    pub fn map_bounds(&self) -> (IVec2, IVec2) {
        self.bounds
    }

    pub fn nearest_map_cell(&self, world_position: Vec3) -> IVec2 {
        let local = self
            .root
            .compute_affine()
            .inverse()
            .transform_point3(world_position);
        (Vec2::new(local.x, local.z) / CELL_SIZE).round().as_ivec2()
    }

    fn apply(&self, mut player: Player, action: Action) -> Option<Player> {
        let from = self.cells.get(&player.cell)?;
        if from.view.is_some() {
            return None;
        }
        match action {
            Action::TurnLeft => player.facing = (player.facing + 3) % DIRECTIONS.len(),
            Action::TurnRight => player.facing = (player.facing + 1) % DIRECTIONS.len(),
            Action::Forward | Action::Backward => {
                let facing = player.direction();
                let step = if matches!(action, Action::Forward) {
                    facing
                } else {
                    -facing
                };
                let destination = player.cell + step;
                let to = self.cells.get(&destination)?;
                let rise = if from.room == "Surface" {
                    MAX_SURFACE_RISE
                } else {
                    MARKER_TOLERANCE
                };
                if from.room != to.room || (from.center.y - to.center.y).abs() > rise {
                    return None;
                }
                player.cell = destination;
            }
            Action::Interact | Action::Look(_) => return None,
        }
        Some(player)
    }

    fn passage(&self, player: Player) -> Option<(Player, usize)> {
        let from = &self.cells[&player.cell];
        let cross = |facing: usize| {
            let cell = player.cell + DIRECTIONS[facing];
            let to = self.cells.get(&cell)?;
            if from.room == to.room || (from.center.y - to.center.y).abs() > MARKER_TOLERANCE {
                return None;
            }
            let midpoint = from.center.midpoint(to.center);
            let passage = self.passages.iter().position(|passage| {
                passage.center.distance_squared(midpoint) <= MARKER_TOLERANCE * MARKER_TOLERANCE
            })?;
            // При старте в фиксированном отсеке позиции до входа ещё нет.
            let facing = if from.view.is_some() {
                (facing + 2) % DIRECTIONS.len()
            } else {
                facing
            };
            let facing = to.view.map_or(facing, heading);
            Some((Player { cell, facing }, passage))
        };
        if from.view.is_some() {
            (0..DIRECTIONS.len()).find_map(cross)
        } else {
            cross(player.facing)
        }
    }

    pub fn camera(&self, player: Player) -> Transform {
        let cell = &self.cells[&player.cell];
        if let Some(view) = cell.view {
            return Transform::from_translation(self.root.transform_point(view.translation))
                .with_rotation(self.root.rotation * view.rotation);
        }
        let yaw = Quat::from_rotation_y(-FRAC_PI_2 * player.facing as f32);
        Transform::from_translation(
            self.root
                .transform_point(cell.center + Vec3::Y * self.eye_height),
        )
        .with_rotation(self.root.rotation * yaw * Quat::from_rotation_x(self.pitch))
    }
}

fn heading(camera: Transform) -> usize {
    let forward = camera.forward();
    let direction = (forward.x.atan2(-forward.z) / FRAC_PI_2).round() as i32;
    direction.rem_euclid(4) as usize
}

fn cell_at(position: Vec3) -> Option<IVec2> {
    let point = Vec2::new(position.x, position.z);
    let cell = (point / CELL_SIZE).round();
    (point.distance_squared(cell * CELL_SIZE) <= MARKER_TOLERANCE * MARKER_TOLERANCE)
        .then(|| cell.as_ivec2())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_interior() -> Result<Interior, &'static str> {
        let markers = [
            ("Position_Corridor_1", Vec3::ZERO),
            ("Position_Corridor_2", Vec3::NEG_Z * CELL_SIZE),
            ("Position_Storage_1", Vec3::X * CELL_SIZE),
            ("Position_Workshop_2", Vec3::new(CELL_SIZE, 0.0, -CELL_SIZE)),
            ("Position_Observation_1", Vec3::NEG_X * CELL_SIZE),
            ("Door_Storage", Vec3::X * CELL_SIZE / 2.0),
            ("Passage_Observation", Vec3::NEG_X * CELL_SIZE / 2.0),
            ("RoomView_Storage", Vec3::new(1.72, 1.6, 0.0)),
            ("RoomView_Workshop", Vec3::new(1.72, 1.6, -CELL_SIZE)),
            ("RoomView_Observation", Vec3::new(-1.72, 1.6, 0.0)),
        ];
        Interior::new(
            Transform::IDENTITY,
            Transform::from_xyz(0.0, 1.6, 0.0),
            PerspectiveProjection::default(),
            markers.map(|(name, center)| {
                let pose = Transform::from_translation(center);
                let pose = if name == "RoomView_Storage" {
                    pose.looking_to(Vec3::X, Vec3::Y)
                } else {
                    pose
                };
                (name.to_owned(), pose)
            }),
        )
        .ok_or("invalid layout")
    }

    #[test]
    fn crosses_gentle_snow_slopes_and_boards_only_at_rest() -> Result<(), &'static str> {
        let markers = [
            ("Position_Surface_1", Vec3::ZERO),
            ("Position_Surface_2", Vec3::new(0.0, 0.44, -CELL_SIZE)),
            ("Position_Surface_3", Vec3::new(0.0, 2.0, -2.0 * CELL_SIZE)),
            ("BoardingPoint", Vec3::ZERO),
        ];
        let map = Interior::new(
            Transform::IDENTITY,
            Transform::from_xyz(0.0, 1.65, 0.0),
            PerspectiveProjection::default(),
            markers.map(|(name, center)| (name.to_owned(), Transform::from_translation(center))),
        )
        .ok_or("surface")?;
        let mut movement = Movement::new(map.start);
        assert!(movement.can_board(&map));
        movement.request(Action::Forward);
        movement.advance(&map, Duration::ZERO);
        assert!(!movement.can_board(&map));
        let step = movement.advance(&map, STEP_DURATION).ok_or("slope")?;
        assert!((step.translation.y - 2.09).abs() < 1e-5);
        assert!(!movement.can_board(&map));
        assert!(
            map.apply(movement.map_position(), Action::Forward)
                .is_none()
        );
        movement.request(Action::Backward);
        movement.advance(&map, Duration::ZERO);
        movement.advance(&map, STEP_DURATION);
        assert!(movement.can_board(&map));
        Ok(())
    }

    #[test]
    fn follows_doorways_and_rotates_relative_to_the_current_cell() -> Result<(), &'static str> {
        let interior = test_interior()?;
        let start = interior.start;
        assert!(interior.apply(start, Action::Backward).is_none());
        let corridor = interior.apply(start, Action::Forward).ok_or("corridor")?;
        assert_eq!(corridor.cell, IVec2::NEG_Y);
        let wall = interior.apply(corridor, Action::TurnRight).ok_or("turn")?;
        assert!(interior.apply(wall, Action::Forward).is_none());
        let right = interior.apply(start, Action::TurnRight).ok_or("turn")?;
        assert!(interior.camera(right).forward().abs_diff_eq(Vec3::X, 1e-5));
        assert!(interior.apply(right, Action::Forward).is_none());
        let (storage, _) = interior.passage(right).ok_or("door")?;
        assert_eq!(storage.cell, IVec2::X);
        assert!(interior.apply(storage, Action::Backward).is_none());
        assert!(interior.apply(storage, Action::TurnRight).is_none());
        let (returned, _) = interior.passage(storage).ok_or("return")?;
        assert_eq!(returned.cell, start.cell);
        Ok(())
    }

    #[test]
    fn opens_the_door_before_crossing_into_a_fixed_room() -> Result<(), &'static str> {
        let interior = test_interior()?;
        let at_door = interior
            .apply(interior.start, Action::TurnRight)
            .ok_or("turn")?;
        let mut movement = Movement::new(at_door);
        movement.request(Action::Interact);
        movement.advance(&interior, Duration::ZERO);
        let opening = movement
            .advance(&interior, DOOR_DURATION)
            .ok_or("opening")?;
        assert!(
            opening
                .translation
                .abs_diff_eq(interior.camera(at_door).translation, 1e-5)
        );
        assert_eq!(movement.door_animation(&interior), Some(("Storage", 1.0)));
        assert!(movement.fixed_room(&interior).is_none());
        assert_eq!(movement.room_view_weight(&interior, "Storage"), 0.0);

        let arrival = movement
            .advance(&interior, STEP_DURATION)
            .ok_or("arrived")?;
        assert_eq!(arrival.translation.x, 1.72);
        movement.advance(&interior, DOOR_DURATION);
        assert!(movement.door_animation(&interior).is_none());
        assert_eq!(movement.fixed_room(&interior), Some("Storage"));
        assert_eq!(movement.room_view_weight(&interior, "Storage"), 1.0);
        movement.request(Action::TurnRight);
        assert!(movement.advance(&interior, Duration::ZERO).is_none());
        movement.request(Action::Interact);
        movement.advance(&interior, Duration::ZERO);
        let halfway_back = movement
            .advance(&interior, DOOR_DURATION + STEP_DURATION / 2)
            .ok_or("return step")?;
        assert!((0.0..arrival.translation.x).contains(&halfway_back.translation.x));
        assert!((movement.room_view_weight(&interior, "Storage") - 0.5).abs() < 1e-5);
        assert!(halfway_back.forward().abs_diff_eq(*arrival.forward(), 1e-5));
        let back = movement
            .advance(&interior, DOOR_DURATION + STEP_DURATION / 2)
            .ok_or("returned to corridor")?;
        assert_eq!(back, interior.camera(at_door));
        assert_eq!(movement.map_position().direction(), at_door.direction());
        Ok(())
    }

    #[test]
    fn crosses_an_open_passage_into_a_fixed_room() -> Result<(), &'static str> {
        let interior = test_interior()?;
        let at_passage = interior
            .apply(interior.start, Action::TurnLeft)
            .ok_or("turn")?;
        let mut movement = Movement::new(at_passage);
        movement.request(Action::Interact);
        movement.advance(&interior, Duration::ZERO);
        let halfway = movement
            .advance(&interior, STEP_DURATION / 2)
            .ok_or("crossing")?;
        assert_eq!(halfway.translation.x, -0.86);
        assert!(movement.door_animation(&interior).is_none());
        assert!(movement.fixed_room(&interior).is_none());

        let view = movement
            .advance(&interior, STEP_DURATION / 2)
            .ok_or("arrival")?;
        assert_eq!(view.translation.x, -1.72);
        assert_eq!(movement.fixed_room(&interior), Some("Observation"));
        assert_eq!(movement.map_position().direction(), IVec2::NEG_Y);
        for action in [Action::Forward, Action::Backward, Action::TurnRight] {
            movement.request(action);
            assert!(movement.advance(&interior, Duration::ZERO).is_none());
        }

        movement.request(Action::Interact);
        movement.advance(&interior, Duration::ZERO);
        assert!(movement.door_animation(&interior).is_none());
        let back = movement.advance(&interior, STEP_DURATION).ok_or("return")?;
        assert_eq!(back, interior.camera(at_passage));
        assert_eq!(movement.map_position().direction(), at_passage.direction());
        assert!(movement.fixed_room(&interior).is_none());
        Ok(())
    }

    #[test]
    fn backs_out_when_starting_in_a_fixed_room() -> Result<(), &'static str> {
        let interior = test_interior()?;
        let at_door = interior
            .apply(interior.start, Action::TurnRight)
            .ok_or("turn")?;
        let (room, _) = interior.passage(at_door).ok_or("room")?;
        let mut movement = Movement::new(room);
        movement.request(Action::Interact);
        movement.advance(&interior, Duration::ZERO);
        let back = movement
            .advance(&interior, STEP_DURATION + 2 * DOOR_DURATION)
            .ok_or("exit from the starting room")?;
        assert_eq!(back, interior.camera(at_door));
        Ok(())
    }

    #[test]
    fn animates_between_cells_and_buffers_one_turn() -> Result<(), &'static str> {
        let interior = test_interior()?;
        let mut movement = Movement::new(interior.start);
        movement.request(Action::Backward);
        assert!(movement.advance(&interior, Duration::ZERO).is_none());
        assert!(movement.advance(&interior, STEP_DURATION).is_none());

        movement.request(Action::Forward);
        assert!(movement.advance(&interior, Duration::ZERO).is_none());
        let quarter = movement
            .advance(&interior, STEP_DURATION / 4)
            .ok_or("no intermediate pose")?;
        assert!((-CELL_SIZE / 2.0..0.0).contains(&quarter.translation.z));
        assert_eq!(movement.map_position().cell(), IVec2::ZERO);
        let halfway = movement
            .advance(&interior, STEP_DURATION / 4)
            .ok_or("no midpoint")?;
        assert_eq!(halfway.translation.z, -CELL_SIZE / 2.0);
        assert_eq!(movement.map_position().cell(), IVec2::NEG_Y);

        movement.request(Action::Forward);
        movement.request(Action::TurnLeft);
        let end = movement
            .advance(&interior, STEP_DURATION / 2)
            .ok_or("step did not finish")?;
        assert_eq!(end.translation.z, -CELL_SIZE);
        assert_eq!(movement.map_position().direction(), IVec2::NEG_Y);

        let turning = movement
            .advance(&interior, TURN_DURATION / 2)
            .ok_or("buffered turn was lost")?;
        assert_eq!(turning.translation, end.translation);
        assert!(
            turning
                .forward()
                .abs_diff_eq(Vec3::new(-1.0, 0.0, -1.0).normalize(), 1e-5)
        );
        assert_eq!(movement.map_position().direction(), IVec2::NEG_X);
        let completed = movement
            .advance(&interior, TURN_DURATION / 2)
            .ok_or("turn did not finish")?;
        assert!(completed.forward().abs_diff_eq(Vec3::NEG_X, 1e-5));
        assert!(movement.advance(&interior, TURN_DURATION).is_none());
        Ok(())
    }

    #[test]
    fn look_is_smooth_and_bounded_without_moving_the_player() -> Result<(), &'static str> {
        let interior = test_interior()?;
        let start = interior.start;
        let base = interior.camera(start);

        for (direction, expected) in [
            (LookDirection::Left, Vec3::new(-1.0, 0.0, -1.0).normalize()),
            (LookDirection::Right, Vec3::new(1.0, 0.0, -1.0).normalize()),
            (LookDirection::Up, Vec3::new(0.0, 0.5, -0.75_f32.sqrt())),
            (LookDirection::Down, Vec3::new(0.0, -0.5, -0.75_f32.sqrt())),
        ] {
            let mut movement = Movement::new(start);
            for _ in 0..15 {
                movement.request(Action::Look(direction));
            }
            let first = movement
                .advance(&interior, Duration::from_millis(50))
                .ok_or("look did not start")?;
            assert_ne!(first.rotation, base.rotation);
            assert!(!first.forward().abs_diff_eq(expected, 1e-5));

            let limit = movement
                .advance(&interior, Duration::from_millis(300))
                .ok_or("look did not reach the limit")?;
            assert!(limit.forward().abs_diff_eq(expected, 1e-5));
            assert_eq!(limit.translation, base.translation);
            movement.request(Action::Look(direction));
            assert!(movement.advance(&interior, STEP_DURATION).is_none());
            assert_eq!(movement.map_position().cell(), start.cell());
            assert_eq!(movement.map_position().direction(), start.direction());
        }
        Ok(())
    }

    #[test]
    fn normal_step_recenters_the_camera_and_follows_the_original_heading()
    -> Result<(), &'static str> {
        let interior = test_interior()?;
        let mut movement = Movement::new(interior.start);
        movement.request(Action::Forward);
        movement.request(Action::Look(LookDirection::Right));
        let looked = movement
            .advance(&interior, STEP_DURATION)
            .ok_or("look did not start")?;
        let base = interior.camera(interior.start);
        assert_eq!(looked.translation, base.translation);
        assert!(looked.forward().x > 0.0);

        movement.request(Action::Forward);
        movement.advance(&interior, Duration::ZERO);
        let stepped = movement.advance(&interior, STEP_DURATION).ok_or("step")?;
        assert_eq!(stepped.translation, base.translation - Vec3::Z * CELL_SIZE);
        assert_eq!(stepped.rotation, base.rotation);
        Ok(())
    }

    #[test]
    fn look_in_a_fixed_room_uses_its_authored_camera() -> Result<(), &'static str> {
        let interior = test_interior()?;
        let at_door = interior
            .apply(interior.start, Action::TurnRight)
            .ok_or("turn")?;
        let (room, _) = interior.passage(at_door).ok_or("room")?;
        let mut movement = Movement::new(room);
        for _ in 0..3 {
            movement.request(Action::Look(LookDirection::Left));
        }
        movement.request(Action::Look(LookDirection::Up));
        let looked = movement
            .advance(&interior, Duration::from_millis(400))
            .ok_or("look in the room")?;
        let expected = Quat::from_rotation_y(45.0_f32.to_radians())
            * interior.camera(room).rotation
            * Quat::from_rotation_x(15.0_f32.to_radians());
        assert!(looked.rotation.abs_diff_eq(expected, 1e-5));
        assert_eq!(looked.translation, interior.camera(room).translation);
        assert_eq!(movement.fixed_room(&interior), Some("Storage"));

        movement.request(Action::Interact);
        movement.advance(&interior, Duration::ZERO);
        let back = movement
            .advance(&interior, STEP_DURATION + 2 * DOOR_DURATION)
            .ok_or("exit from the room")?;
        assert_eq!(back, interior.camera(at_door));
        Ok(())
    }
}
