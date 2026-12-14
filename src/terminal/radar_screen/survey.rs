use std::time::Instant;

use bevy::math::IVec2;
use ratatui::text::Line;

use crate::{
    blender_scene::{SurveyArea, SurveySite},
    locale::RadarStrings,
    render::RadarView,
    ship::CELL_SIZE,
};

use super::{OPEN_CELL, SHIP, TEXT, distance_text};

const PULSE_PERIOD: f32 = 5.0;
const SWEEP_TIME: f32 = 3.0;
const ECHO_TIME: f32 = 0.9;
const ECHO_RADIUS: f32 = 12.0 * CELL_SIZE;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Pulse {
    Sweep(f32),
    Echo(f32),
    Idle,
}

impl Pulse {
    fn at(elapsed: f32, distance: f32) -> Self {
        let phase = elapsed % PULSE_PERIOD;
        if phase < SWEEP_TIME {
            Self::Sweep(distance * (phase / SWEEP_TIME))
        } else if phase < SWEEP_TIME + ECHO_TIME {
            Self::Echo(ECHO_RADIUS * ((phase - SWEEP_TIME) / ECHO_TIME))
        } else {
            Self::Idle
        }
    }
}

#[derive(Default)]
pub(super) struct SurveyProgress {
    count: usize,
    result: Option<SurveyResult>,
    pulse_start: Option<Instant>,
}

enum SurveyResult {
    Mismatch(IVec2),
    Found(char),
}

impl SurveyProgress {
    pub(super) fn restart_pulse(&mut self) {
        self.pulse_start = Some(Instant::now());
    }

    pub(super) fn pulse(&self, distance: f32) -> Pulse {
        self.pulse_start.map_or(Pulse::Idle, |start| {
            Pulse::at(start.elapsed().as_secs_f32(), distance)
        })
    }

    pub(super) fn confirmed<'a>(&self, area: &'a SurveyArea) -> &'a [SurveySite] {
        &area.sites[..self.count.min(area.sites.len())]
    }

    pub(super) fn current<'a>(&self, area: &'a SurveyArea) -> Option<&'a SurveySite> {
        area.sites.get(self.count)
    }

    pub(super) fn check(&mut self, area: &SurveyArea, cursor: IVec2) {
        if let Some(site) = self.current(area) {
            self.result = Some(if site.cell == cursor {
                self.count += 1;
                self.restart_pulse();
                SurveyResult::Found(site.id)
            } else {
                SurveyResult::Mismatch(cursor)
            });
        }
    }

    pub(super) fn lines<'a>(
        &self,
        map: RadarView<'_>,
        cursor: IVec2,
        strings: &'a RadarStrings,
    ) -> Vec<Line<'a>> {
        let Some(area) = map.survey else {
            return Vec::new();
        };
        let labels = &strings.survey;
        let progress = labels
            .progress
            .replace("{found}", &self.count.to_string())
            .replace("{total}", &area.sites.len().to_string());
        let mut lines = vec![Line::styled(progress, TEXT), Line::default()];
        if let Some(site) = self.current(area) {
            lines.push(Line::styled(
                labels.site.replace("{id}", &site.id.to_string()),
                SHIP,
            ));
            lines.push(Line::styled(&labels.readings, OPEN_CELL));
            let comparison = labels
                .comparison
                .replace(
                    "{expected}",
                    &distance_text(distance_tenths(map.origin, site.cell), strings),
                )
                .replace(
                    "{actual}",
                    &distance_text(distance_tenths(map.origin, cursor), strings),
                );
            lines.push(Line::styled(comparison, TEXT));
        } else {
            lines.push(Line::styled(&labels.complete, SHIP));
        }
        let state = if map.terrain.has_cell(cursor) {
            &strings.walkable
        } else {
            &strings.blocked
        };
        lines.extend([
            Line::default(),
            Line::styled(super::coordinates(map.origin - cursor, strings), TEXT),
            Line::styled(state, TEXT),
        ]);
        match self.result {
            Some(SurveyResult::Mismatch(cell)) if cell == cursor => {
                lines.push(Line::styled(&labels.mismatch, SHIP));
            }
            Some(SurveyResult::Found(id)) => lines.push(Line::styled(
                labels.found.replace("{id}", &id.to_string()),
                SHIP,
            )),
            _ => {}
        }
        lines
    }
}

pub(super) fn distance_tenths(from: IVec2, to: IVec2) -> u32 {
    (distance_metres(from, to) * 10.0).round() as u32
}

pub(super) fn distance_metres(from: IVec2, to: IVec2) -> f32 {
    (from - to).as_vec2().length() * CELL_SIZE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echo_starts_at_the_end_of_each_outgoing_pulse() {
        assert_eq!(Pulse::at(1.5, 120.0), Pulse::Sweep(60.0));
        assert_eq!(Pulse::at(3.0, 120.0), Pulse::Echo(0.0));
        assert!(
            matches!(Pulse::at(3.45, 120.0), Pulse::Echo(radius) if (radius - 14.4).abs() < 0.01)
        );
        assert!(matches!(Pulse::at(3.89, 120.0), Pulse::Echo(radius) if radius > 28.0));
        assert_eq!(Pulse::at(4.0, 120.0), Pulse::Idle);
        assert_eq!(Pulse::at(6.5, 120.0), Pulse::Sweep(60.0));
    }
}
