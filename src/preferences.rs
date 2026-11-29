use std::{fs, io, path::Path, process};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub ascii_fill: bool,
}

impl Preferences {
    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read(path) {
            Ok(json) => serde_json::from_slice(&json).map_err(io::Error::other),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    pub fn save(self, path: &Path) -> io::Result<()> {
        let mut json = serde_json::to_string_pretty(&self).map_err(io::Error::other)?;
        json.push('\n');
        // Пишем рядом с файлом настроек, чтобы заменить его целиком одной операцией.
        let temporary = path.with_extension(format!("{}.tmp", process::id()));
        fs::write(&temporary, json)
            .and_then(|()| fs::rename(&temporary, path))
            .inspect_err(|_| {
                let _ = fs::remove_file(&temporary);
            })
    }
}
