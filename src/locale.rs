use std::{collections::HashMap, error::Error, fs, path::Path};

use serde::Deserialize;

#[derive(Deserialize)]
pub struct Strings {
    pub status: String,
    pub running: String,
    pub paused: String,
    pub loading: String,
    pub small_terminal: String,
    pub frame_timeout: String,
    pub terminal_required: String,
    pub usage: String,
    pub benchmark: String,
    pub menu: MenuStrings,
    pub settings: SettingsStrings,
    pub ship: ShipStrings,
    pub location: LocationStrings,
    pub inventory: InventoryStrings,
    pub ship_rooms: HashMap<String, RoomStrings>,
    pub terminal_benchmark: TerminalBenchmarkStrings,
}

#[derive(Deserialize)]
pub struct MenuStrings {
    pub title: String,
    pub ship: String,
    pub stage: String,
    pub settings: String,
    pub exit: String,
    pub scene_unavailable: String,
}

#[derive(Deserialize)]
pub struct SettingsStrings {
    pub title: String,
    pub ascii_fill: String,
    pub enabled: String,
    pub disabled: String,
    pub preview: String,
    pub load_error: String,
    pub save_error: String,
}

#[derive(Deserialize)]
pub struct ShipStrings {
    pub scene_unavailable: String,
    pub interior_unavailable: String,
}

#[derive(Deserialize)]
pub struct RoomStrings {
    pub name: String,
    #[serde(default)]
    pub actions: Vec<RoomActionStrings>,
    #[serde(default)]
    pub dialogue: Vec<String>,
}

#[derive(Deserialize)]
pub struct LocationStrings {
    pub unavailable: String,
}

#[derive(Deserialize)]
pub struct InventoryStrings {
    pub title: String,
    pub inspection: String,
    pub integrity: String,
    pub indicator_relay: String,
    pub indicator_handshake: String,
    pub indicator_matrix: String,
    pub indicator_circuit: String,
    pub system_report: SystemReportStrings,
    pub operational: String,
    pub damaged: String,
    pub critical: String,
    pub offline: String,
    pub effects: String,
    pub frost: String,
    pub self_repair: String,
    pub empty: String,
    pub unavailable: String,
    pub repair_kit: ItemStrings,
    pub battery: ItemStrings,
    pub ice_sample: ItemStrings,
    pub pass: ItemStrings,
}

#[derive(Deserialize)]
pub struct ItemStrings {
    pub name: String,
    pub description: String,
}

#[derive(Deserialize)]
pub struct SystemReportStrings {
    pub title: String,
    pub model: String,
    pub os: String,
    pub os_name: String,
    pub processor: String,
    pub charge: String,
    pub chassis: String,
    pub chassis_healthy: String,
    pub chassis_damaged: String,
    pub chassis_critical: String,
    pub no_data: String,
}

#[derive(Deserialize)]
pub struct RoomActionStrings {
    pub label: String,
    pub result: DialogueText,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum DialogueText {
    Single(String),
    Sequence(Vec<String>),
}

impl DialogueText {
    pub fn pages(&self) -> &[String] {
        match self {
            Self::Single(text) => std::slice::from_ref(text),
            Self::Sequence(pages) => pages,
        }
    }
}

#[derive(Deserialize)]
pub struct TerminalBenchmarkStrings {
    pub monochrome: String,
    pub rgb: String,
    pub result: String,
    pub invalid_size: String,
    pub resized: String,
}

impl Strings {
    pub fn load(directory: &Path, name: &str) -> Result<Self, Box<dyn Error>> {
        let path = directory.join(format!("{name}.toml"));
        let mut labels = load_table(&path)?;
        if name != "ru" {
            let defaults = load_table(&directory.join("ru.toml"))?;
            for section in [
                "menu",
                "settings",
                "ship",
                "location",
                "inventory",
                "ship_rooms",
                "terminal_benchmark",
            ] {
                if let Some(default) = defaults.get(section).and_then(toml::Value::as_table) {
                    let current = labels
                        .entry(section)
                        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
                    if let Some(current) = current.as_table_mut() {
                        merge_defaults(current, default);
                    }
                }
            }
        }
        labels
            .try_into()
            .map_err(|error| format!("{} ({error})", path.display()).into())
    }
}

fn merge_defaults(current: &mut toml::Table, defaults: &toml::Table) {
    for (key, value) in defaults {
        match current.get_mut(key) {
            Some(toml::Value::Table(table)) => {
                if let Some(default) = value.as_table() {
                    merge_defaults(table, default);
                }
            }
            Some(_) => {}
            None => {
                current.insert(key.clone(), value.clone());
            }
        }
    }
}

fn load_table(path: &Path) -> Result<toml::Table, Box<dyn Error>> {
    let source =
        fs::read_to_string(path).map_err(|error| format!("{} ({error})", path.display()))?;
    toml::from_str(&source).map_err(|error| format!("{} ({error})", path.display()).into())
}
