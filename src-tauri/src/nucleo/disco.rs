use std::fs;
use std::path::{Component, Path, PathBuf};

use thiserror::Error;

use super::listado::Entrada;
use super::nombres::{sanitizar, sin_consulta};

/// Desde este largo, Windows necesita el prefijo `\\?\`.
#[cfg(windows)]
const LARGO_SEGURO: usize = 240;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ErrorRuta {
    #[error("La ruta sale de la carpeta de descargas: {0}")]
    FueraDeLaCarpeta(String),
}

/// Lo que ya está descargado de un curso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EstadoEnDisco {
    pub materiales: usize,
    pub videos: usize,
    /// Grabaciones que Zoom ya borró (`.skip`): no cuentan como faltantes.
    pub videos_no_disponibles: usize,
}

/// `<base>/<periodo>/<curso>`. Los nombres sanitizados no pueden salir de la base.
pub fn carpeta_curso(base: &Path, entrada: &Entrada) -> PathBuf {
    base.join(sanitizar(&entrada.periodo))
        .join(sanitizar(&entrada.nombre))
}

/// Ruta final de un archivo. Rechaza `..`, unidades y rutas absolutas: la caché pudo ser editada.
pub fn ruta_archivo(carpeta: &Path, relativa: &str) -> Result<PathBuf, ErrorRuta> {
    let mut ruta = carpeta.to_path_buf();
    for parte in Path::new(relativa).components() {
        match parte {
            // Los dos puntos abrirían un flujo alterno de NTFS.
            Component::Normal(p) if !p.to_string_lossy().contains(':') => ruta.push(p),
            _ => return Err(ErrorRuta::FueraDeLaCarpeta(relativa.to_owned())),
        }
    }
    if ruta == carpeta {
        return Err(ErrorRuta::FueraDeLaCarpeta(relativa.to_owned()));
    }
    Ok(ruta_larga(ruta))
}

#[cfg(windows)]
fn ruta_larga(ruta: PathBuf) -> PathBuf {
    let Ok(absoluta) = std::path::absolute(&ruta) else {
        return ruta;
    };
    let texto = absoluta.to_string_lossy();
    if texto.encode_utf16().count() < LARGO_SEGURO || texto.starts_with(r"\\?\") {
        return ruta;
    }
    match texto.strip_prefix(r"\\") {
        Some(red) => PathBuf::from(format!(r"\\?\UNC\{red}")),
        None => PathBuf::from(format!(r"\\?\{texto}")),
    }
}

#[cfg(not(windows))]
fn ruta_larga(ruta: PathBuf) -> PathBuf {
    ruta
}

/// Marca un archivo como bajado de internet, para que Windows y Office lo abran con cuidado.
#[cfg(windows)]
pub fn marcar_de_internet(ruta: &Path, url: &str) -> std::io::Result<()> {
    let mut flujo = ruta.as_os_str().to_owned();
    flujo.push(":Zone.Identifier");
    let origen = sin_consulta(url);
    fs::write(
        flujo,
        format!("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl={origen}\r\n"),
    )
}

#[cfg(not(windows))]
pub fn marcar_de_internet(_: &Path, _: &str) -> std::io::Result<()> {
    Ok(())
}

/// Un archivo cuenta como descargado si existe y no está vacío.
pub fn descargado(ruta: &Path) -> bool {
    fs::metadata(ruta).is_ok_and(|m| m.is_file() && m.len() > 0)
}

pub fn estado_en_disco(base: &Path, entrada: &Entrada) -> EstadoEnDisco {
    let carpeta = carpeta_curso(base, entrada);
    let esta = |relativa: &str| ruta_archivo(&carpeta, relativa).is_ok_and(|r| descargado(&r));
    let mut estado = EstadoEnDisco {
        materiales: entrada
            .materiales
            .iter()
            .filter(|m| esta(&m.archivo))
            .count(),
        ..EstadoEnDisco::default()
    };
    for video in &entrada.videos {
        if esta(&format!("{}.mp4", video.archivo)) {
            estado.videos += 1;
        } else if ruta_archivo(&carpeta, &format!("{}.skip", video.archivo))
            .is_ok_and(|r| r.exists())
        {
            estado.videos_no_disponibles += 1;
        }
    }
    estado
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn rechaza_rutas_que_escapan() {
        let carpeta = Path::new("base");
        for mala in ["../x", "a/../../x", "/x", "", "a.pdf:oculto", r"C:\x"] {
            assert!(ruta_archivo(carpeta, mala).is_err(), "ruta {mala:?}");
        }
        assert!(ruta_archivo(carpeta, "Semana 01/a..pdf").is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn prefija_las_rutas_largas() {
        let larga = format!("Semana 01/{}.pdf", "a".repeat(230));
        let ruta = ruta_archivo(Path::new(r"C:\base"), &larga).unwrap();
        assert!(
            ruta.to_string_lossy()
                .starts_with(r"\\?\C:\base\Semana 01\")
        );
        let red = ruta_archivo(Path::new(r"\\servidor\base"), &larga).unwrap();
        assert!(red.to_string_lossy().starts_with(r"\\?\UNC\servidor\base\"));
    }
}
