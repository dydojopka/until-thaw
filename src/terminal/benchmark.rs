use std::{
    io,
    time::{Duration, Instant},
};

use crossterm::{
    event::{self, Event, KeyEventKind},
    style::force_color_output,
};
use ratatui::{
    DefaultTerminal,
    buffer::Buffer,
    layout::{Rect, Size},
    style::Color,
};

use crate::locale::TerminalBenchmarkStrings;

use super::{draw_line, is_exit_key, with_terminal};

const WARMUP: Duration = Duration::from_secs(1);
const MEASUREMENT: Duration = Duration::from_secs(5);
const PATTERN: [(char, Color); 2] = [
    ('x', Color::Rgb(150, 174, 192)),
    ('+', Color::Rgb(189, 162, 137)),
];

struct Sample {
    frames: u64,
    elapsed: Duration,
}

pub fn run(strings: &TerminalBenchmarkStrings) -> io::Result<()> {
    force_color_output(true);
    let (size, samples) = with_terminal(|terminal| {
        let size = terminal.size()?;
        if size.width == 0 || size.height < 2 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                strings.invalid_size.clone(),
            ));
        }

        let mut samples = Vec::new();
        for (mode, colored) in [(&strings.monochrome, false), (&strings.rgb, true)] {
            let title = strings.title.replace("{mode}", mode);
            let Some(sample) = measure(terminal, size, colored, &title, &strings.resized)? else {
                break;
            };
            samples.push((mode, sample));
        }
        Ok((size, samples))
    })?;

    let rows = size.height - 1;
    let cells_per_frame = u32::from(size.width) * u32::from(rows);
    for (mode, sample) in samples {
        let seconds = sample.elapsed.as_secs_f64();
        let fps = sample.frames as f64 / seconds;
        let cells_per_second = fps * f64::from(cells_per_frame);
        println!(
            "{}",
            strings
                .result
                .replace("{mode}", mode)
                .replace("{columns}", &size.width.to_string())
                .replace("{rows}", &rows.to_string())
                .replace("{frames}", &sample.frames.to_string())
                .replace("{seconds}", &format!("{seconds:.2}"))
                .replace("{fps}", &format!("{fps:.1}"))
                .replace("{cells_per_second}", &format!("{cells_per_second:.0}"))
        );
    }
    Ok(())
}

fn measure(
    terminal: &mut DefaultTerminal,
    size: Size,
    colored: bool,
    title: &str,
    resized: &str,
) -> io::Result<Option<Sample>> {
    let warmup = Instant::now();
    let mut started = None;
    let mut frames = 0;
    let mut inverted = false;

    loop {
        if event::poll(Duration::ZERO)?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
            && is_exit_key(key)
        {
            return Ok(None);
        }

        let drawn = terminal.draw(|frame| {
            let area = frame.area();
            draw_line(frame, area, area.y, title, Color::LightCyan);
            let body = Rect::new(
                area.x,
                area.y.saturating_add(1),
                area.width,
                area.height.saturating_sub(1),
            );
            draw_pattern(frame.buffer_mut(), body, colored, inverted);
        })?;
        if drawn.area.as_size() != size {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                resized.to_owned(),
            ));
        }
        inverted = !inverted;

        let now = Instant::now();
        if let Some(start) = started {
            frames += 1;
            let elapsed = now - start;
            if elapsed >= MEASUREMENT {
                return Ok(Some(Sample { frames, elapsed }));
            }
        } else if now - warmup >= WARMUP {
            started = Some(now);
        }
    }
}

fn draw_pattern(buffer: &mut Buffer, area: Rect, colored: bool, inverted: bool) {
    // Смена фазы меняет символ в каждой ячейке, поэтому Ratatui отправляет весь узор.
    for position in area.positions() {
        let index = (usize::from(position.x) + usize::from(position.y) + usize::from(inverted)) % 2;
        let (symbol, color) = PATTERN[index];
        let foreground = if colored { color } else { Color::Reset };
        buffer[position].set_char(symbol).set_fg(foreground);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cell_changes_glyph_between_phases() {
        let area = Rect::new(0, 1, 7, 3);
        for colored in [false, true] {
            let mut before = Buffer::empty(area);
            let mut after = Buffer::empty(area);
            draw_pattern(&mut before, area, colored, false);
            draw_pattern(&mut after, area, colored, true);

            for position in area.positions() {
                assert_ne!(before[position].symbol(), after[position].symbol());
                assert_eq!(before[position].fg != after[position].fg, colored);
            }
        }
    }
}
