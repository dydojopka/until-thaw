mod blender_scene;
mod inventory;
mod locale;
mod menu;
mod preferences;
mod rack;
mod render;
mod scene;
mod ship;
mod storage;
mod storm;
mod terminal;

use std::{
    error::Error,
    io::{self, IsTerminal},
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, Instant},
};

use locale::Strings;
use render::{Renderer, View};
use scene::{Load, Settings};

#[derive(PartialEq, Eq)]
enum Mode {
    Menu,
    ShipPreview,
    Location(String),
    UncappedScene,
    GpuBenchmark,
    TerminalBenchmark,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let executable = std::env::current_exe().ok();
    let root = locate_resources(std::env::current_dir()?, executable.as_deref());
    let locales = root.join("locales");
    let assets = root.join("assets");
    let settings_path = root.join("settings.json");
    let mut strings = Strings::load(&locales, "ru")?;
    let mut locale = None;
    let mut mode = Mode::Menu;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--benchmark") if mode == Mode::Menu => mode = Mode::GpuBenchmark,
            Some("--uncapped") if mode == Mode::Menu => mode = Mode::UncappedScene,
            Some("--ship-preview") if mode == Mode::Menu => mode = Mode::ShipPreview,
            Some("--location") if mode == Mode::Menu => {
                let value = args.next().ok_or_else(|| strings.usage.clone())?;
                let name = value.to_str().filter(|name| is_resource_id(name));
                mode = Mode::Location(name.ok_or_else(|| strings.usage.clone())?.to_owned());
            }
            Some("--terminal-benchmark") if mode == Mode::Menu => mode = Mode::TerminalBenchmark,
            Some("--locale") if locale.is_none() => {
                let value = args.next().ok_or_else(|| strings.usage.clone())?;
                let name = value
                    .to_str()
                    .filter(|name| is_resource_id(name))
                    .ok_or_else(|| strings.usage.clone())?;
                locale = Some(name.to_owned());
            }
            _ => return Err(strings.usage.into()),
        }
    }
    if let Some(locale) = locale.filter(|name| name != "ru") {
        strings = Strings::load(&locales, &locale)?;
    }

    if mode != Mode::GpuBenchmark && !(io::stdin().is_terminal() && io::stdout().is_terminal()) {
        return Err(strings.terminal_required.into());
    }

    match mode {
        Mode::GpuBenchmark => run_benchmark(&mut Renderer::new(View::Stage, &assets), &strings)?,
        Mode::TerminalBenchmark => terminal::benchmark::run(&strings.terminal_benchmark)?,
        Mode::Menu => terminal::run(
            &mut Renderer::new(View::Menu, &assets),
            &strings,
            View::Menu,
            &settings_path,
        )?,
        Mode::UncappedScene => terminal::run(
            &mut Renderer::new(View::Stage, &assets),
            &strings,
            View::Stage,
            &settings_path,
        )?,
        Mode::ShipPreview => terminal::run(
            &mut Renderer::new(View::ShipPreview, &assets),
            &strings,
            View::ShipPreview,
            &settings_path,
        )?,
        Mode::Location(name) => terminal::run(
            &mut Renderer::new_location(name, &assets),
            &strings,
            View::Location,
            &settings_path,
        )?,
    }
    Ok(())
}

fn is_resource_id(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn locate_resources(working_dir: PathBuf, executable: Option<&Path>) -> PathBuf {
    let has_locales = |folder: &Path| folder.join("locales/ru.toml").is_file();
    if has_locales(&working_dir) {
        return working_dir;
    }

    executable
        .and_then(Path::parent)
        .and_then(|bin_dir| {
            // В готовом дистрибутиве данные лежат рядом с программой.
            // Для сборок Cargo ищем корень исходного проекта выше по дереву.
            bin_dir.ancestors().find(|folder| {
                (*folder == bin_dir || folder.join("Cargo.toml").is_file()) && has_locales(folder)
            })
        })
        .map_or(working_dir, Path::to_path_buf)
}

fn run_benchmark(renderer: &mut Renderer, strings: &Strings) -> io::Result<()> {
    let timeout_error = || io::Error::new(io::ErrorKind::TimedOut, strings.frame_timeout.clone());
    for load in [Load::Basic, Load::Stress] {
        let settings = Settings {
            load,
            paused: false,
        };
        let mut previous = Instant::now();
        let initial_count = renderer.frames_received();
        let waiting_since = previous;
        while renderer.frames_received() == initial_count {
            if waiting_since.elapsed() >= Duration::from_secs(20) {
                return Err(timeout_error());
            }
            let now = Instant::now();
            renderer.update(settings, now - previous);
            previous = now;
        }

        sample(renderer, settings, Duration::from_secs(3), &mut previous);
        let (frames, seconds) = sample(renderer, settings, Duration::from_secs(5), &mut previous);
        if frames == 0 {
            return Err(timeout_error());
        }
        let fps = frames as f64 / seconds;
        println!(
            "{}",
            strings
                .benchmark
                .replace("{objects}", &load.object_count().to_string())
                .replace("{frames}", &frames.to_string())
                .replace("{seconds}", &format!("{seconds:.2}"))
                .replace("{fps}", &format!("{fps:.1}"))
        );
    }
    Ok(())
}

fn sample(
    renderer: &mut Renderer,
    settings: Settings,
    duration: Duration,
    previous: &mut Instant,
) -> (u64, f64) {
    let start = Instant::now();
    let frames_before = renderer.frames_received();
    while start.elapsed() < duration {
        let now = Instant::now();
        renderer.update(settings, now - *previous);
        *previous = now;
    }
    (
        renderer.frames_received() - frames_before,
        start.elapsed().as_secs_f64(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_project_resources_from_cargo_output_directory() {
        let project = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let bin_dir = project.join("target/launch-path-test/release");
        let executable = bin_dir.join("until-thaw");
        assert_eq!(locate_resources(bin_dir, Some(&executable)), project);
    }
}
