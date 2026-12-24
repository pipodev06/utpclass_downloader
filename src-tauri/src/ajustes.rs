//! Preferencias de la app. Nunca incluye la contraseña.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tema {
    #[default]
    Windows,
    Claro,
    Oscuro,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ajustes {
    pub usuario: String,
    pub carpeta: PathBuf,
    pub paralelo: u8,
    pub tema: Tema,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            usuario: String::new(),
            carpeta: std::env::var_os("USERPROFILE")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join("Downloads")
                .join("UTP"),
            paralelo: 4,
            tema: Tema::Windows,
        }
    }
}

fn ruta(datos: &Path) -> PathBuf {
    datos.join("ajustes.json")
}

impl Ajustes {
    /// Lee las preferencias. La primera vez toma la carpeta de descargas de la v2.0.1, si la hay.
    pub fn cargar(datos: &Path, version_anterior: &Path) -> Self {
        if let Some(ajustes) = std::fs::read(ruta(datos))
            .ok()
            .and_then(|d| serde_json::from_slice::<Self>(&d).ok())
        {
            return ajustes.corregidos();
        }
        let mut ajustes = Self::default();
        let anterior = std::fs::read(version_anterior.join("config.json"))
            .ok()
            .and_then(|d| serde_json::from_slice::<Value>(&d).ok());
        if let Some(carpeta) = anterior.as_ref().and_then(|a| a["base_dir"].as_str())
            && !carpeta.is_empty()
        {
            ajustes.carpeta = carpeta.into();
        }
        ajustes
    }

    pub fn corregidos(mut self) -> Self {
        self.paralelo = self.paralelo.clamp(1, 8);
        self
    }

    pub fn guardar(&self, datos: &Path) -> io::Result<()> {
        std::fs::create_dir_all(datos)?;
        let temporal = datos.join("ajustes.tmp");
        std::fs::write(&temporal, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(temporal, ruta(datos))
    }
}
