use super::{Interior, Player, ease, heading};
use bevy::prelude::*;
use std::time::Duration;

pub const OUTER_DOOR: &str = "AirlockOuter";
const DURATION: Duration = Duration::from_secs(3);

#[derive(Default)]
pub(super) struct Ramp {
    pub hinge: Option<Vec3>,
    pub foot: Option<Vec3>,
}

pub struct AirlockTransition {
    pub opening: f32,
    elapsed: Duration,
    boarding: bool,
    route: [Vec3; 4],
    from: Quat,
    to: Quat,
    up: Vec3,
    ship_lens: PerspectiveProjection,
    surface_lens: PerspectiveProjection,
}

pub struct Frame {
    pub pose: Transform,
    pub lens: PerspectiveProjection,
    pub finished: bool,
}

impl AirlockTransition {
    pub fn new(
        ship: &Interior,
        surface: &Interior,
        from: Transform,
        boarding: bool,
    ) -> Option<(Self, Player)> {
        // Камеры старта могут находиться в других клетках, например при проверке локации.
        let (&cell, room) = ship.cells.iter().find(|(_, c)| c.room == "Airlock")?;
        let inside = Player {
            cell,
            facing: heading(room.view?),
        };
        let outside = Player {
            cell: surface.boarding?,
            facing: surface.start.facing,
        };
        surface.cells.get(&outside.cell)?;
        let room_pose = ship.camera(inside);
        let ground_pose = surface.camera(outside);
        let eye = |p| ship.root.transform_point(p + Vec3::Y * ship.eye_height);
        let mut route = [
            room_pose.translation,
            eye(ship.ramp.hinge?),
            eye(ship.ramp.foot?),
            ground_pose.translation,
        ];
        let (target, to) = if boarding {
            route[3] = from.translation;
            (inside, room_pose.rotation)
        } else {
            route[0] = from.translation;
            (outside, ground_pose.rotation)
        };
        Some((
            Self {
                opening: 0.0,
                elapsed: Duration::ZERO,
                boarding,
                route,
                from: from.rotation,
                to,
                up: ship.root.rotation * Vec3::Y,
                ship_lens: ship.projection.clone(),
                surface_lens: surface.projection.clone(),
            },
            target,
        ))
    }

    pub fn advance(&mut self, delta: Duration) -> Frame {
        self.elapsed = self.elapsed.saturating_add(delta).min(DURATION);
        let t = self.elapsed.as_secs_f32();
        let phase = |a: f32, b: f32| ease(((t - a) / (b - a)).clamp(0.0, 1.0));
        let [room, top, foot, ground] = self.route;
        let along = (foot - top).reject_from_normalized(self.up);
        let facing = |dir: Vec3, pitch: f32| {
            Transform::IDENTITY.looking_to(dir, self.up).rotation * Quat::from_rotation_x(pitch)
        };
        let (distance, rotation, opening) = if self.boarding {
            let uphill = facing(-along, 0.21);
            let level = facing(-along, -0.07);
            // Поворот у внутренней двери заканчивается до начала закрытия наружной.
            let rotation = self
                .from
                .slerp(uphill, phase(0.0, 0.55))
                .slerp(level, phase(0.85, 1.58))
                .slerp(facing(along, -0.13), phase(1.66, 2.41))
                .slerp(self.to, phase(2.62, 3.0));
            (
                1.0 - phase(0.48, 2.27),
                rotation,
                phase(0.38, 1.02) * (1.0 - phase(2.48, 3.0)),
            )
        } else {
            let downhill = facing(along, -0.50);
            let rotation = self
                .from
                .slerp(facing(along, -0.13), phase(0.0, 0.36))
                .slerp(downhill, phase(0.84, 1.66))
                .slerp(self.to, phase(2.13, 3.0));
            (
                phase(0.77, 2.95),
                rotation,
                phase(0.26, 0.88) * (1.0 - phase(2.05, 2.68)),
            )
        };
        // Скругляем переломы пути у порога и снега без остановки на каждой точке.
        let deck = top - room;
        let ramp = foot - top;
        let snow = ground - foot;
        let d = (deck.length() + ramp.length() + snow.length()) * distance;
        let on_ramp = rounded_rise(d - deck.length(), deck.length().min(ramp.length()));
        let on_snow = rounded_rise(
            d - deck.length() - ramp.length(),
            ramp.length().min(snow.length()),
        );
        let position = room
            + deck.normalize_or_zero() * (d - on_ramp)
            + ramp.normalize_or_zero() * (on_ramp - on_snow)
            + snow.normalize_or_zero() * on_snow;
        let blend = ease(distance);
        let mut lens = self.ship_lens.clone();
        lens.fov = lens.fov.lerp(self.surface_lens.fov, blend);
        lens.near = lens.near.lerp(self.surface_lens.near, blend);
        lens.far = lens.far.lerp(self.surface_lens.far, blend);
        self.opening = opening;
        Frame {
            pose: Transform::from_translation(position).with_rotation(rotation),
            lens,
            finished: self.elapsed == DURATION,
        }
    }
}

fn rounded_rise(x: f32, adjacent: f32) -> f32 {
    let radius = (adjacent * 0.5).min(0.35);
    if x.abs() >= radius {
        x.max(0.0)
    } else {
        (x + radius).powi(2) / (4.0 * radius)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn maps() -> Result<(Interior, Interior), &'static str> {
        let root = Transform::from_xyz(7.0, -0.05, 2.0).with_rotation(Quat::from_rotation_y(0.7));
        let ship = Interior::new(
            root,
            Transform::from_xyz(0.0, 3.1, -4.8),
            PerspectiveProjection::default(),
            [
                ("Position_Airlock_4", Vec3::new(0.0, 1.5, -4.8)),
                ("RoomView_Airlock", Vec3::new(0.0, 3.1, -3.8)),
                ("RampHinge", Vec3::new(0.0, 1.5, -6.08)),
                ("RampFoot", Vec3::new(0.0, 0.09, -9.02)),
            ]
            .map(|(name, p)| (name.to_owned(), Transform::from_translation(p))),
        )
        .ok_or("ship")?;
        let surface = Interior::new(
            root,
            Transform::from_xyz(0.0, 1.79, -12.0),
            PerspectiveProjection {
                fov: 0.94,
                ..default()
            },
            [
                ("Position_Surface_1", -9.6),
                ("Position_Surface_2", -12.0),
                ("BoardingPoint", -9.6),
            ]
            .map(|(name, z)| (name.to_owned(), Transform::from_xyz(0.0, 0.14, z))),
        )
        .ok_or("surface")?;
        Ok((ship, surface))
    }

    #[test]
    fn crosses_open_hatch_both_ways_and_returns_to_authored_views() -> Result<(), &'static str> {
        let (ship, surface) = maps()?;
        let mut pose = ship.camera(ship.start);
        for boarding in [false, true] {
            let (mut transition, arrival) =
                AirlockTransition::new(&ship, &surface, pose, boarding).ok_or("route")?;
            let start = transition.advance(Duration::ZERO);
            assert!(start.pose.translation.distance(pose.translation) < 1e-4);
            assert!(start.pose.rotation.dot(pose.rotation).abs() > 0.9999);
            assert_eq!(transition.opening, 0.0);
            let mut crossed = false;
            for step in 1..=150 {
                let frame = transition.advance(Duration::from_millis(20));
                assert_eq!(frame.finished, step == 150);
                assert!(frame.pose.translation.distance(pose.translation) < 0.12);
                assert!(frame.pose.rotation.dot(pose.rotation).abs() > 0.99);
                pose = frame.pose;
                let local =
                    ship.root.rotation.inverse() * (pose.translation - ship.root.translation);
                if (local.z + 6.08).abs() < 0.2 {
                    crossed = true;
                    assert_eq!(transition.opening, 1.0);
                    assert!((local.y - 3.1).abs() < 0.13);
                }
            }
            assert!(crossed);
            assert_eq!(transition.opening, 0.0);
            let destination = if boarding { &ship } else { &surface };
            if !boarding {
                assert_eq!(Some(arrival.cell), surface.boarding);
                assert_ne!(arrival.cell, surface.start.cell);
            }
            let expected = destination.camera(arrival);
            assert!(pose.translation.distance(expected.translation) < 1e-4);
            assert!(pose.rotation.dot(expected.rotation).abs() > 0.9999);
            assert_eq!(
                transition.advance(DURATION).lens.fov,
                destination.projection.fov
            );
        }
        Ok(())
    }

    #[test]
    fn missing_ramp_does_not_start_a_partial_transition() -> Result<(), &'static str> {
        let (mut ship, surface) = maps()?;
        ship.ramp.foot = None;
        assert!(AirlockTransition::new(&ship, &surface, ship.camera(ship.start), false).is_none());
        Ok(())
    }
}
