use std::fs;
use std::io;
use std::path::Path;

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::contenido::{Curso, elementos, reuniones};
use super::grabaciones::{Grabacion, grabaciones};
use super::materiales::{Material, materiales};
use super::periodo::etiqueta_periodo;
use super::tareas::{Tarea, marcar_vistas, tareas};
use super::youtube::{EnlaceYoutube, enlaces_youtube};

/// Mismo número y formato que la v2.0.1, para heredar sus nombres. Se sube si cambia la forma.
const VERSION: u32 = 2;

/// Todo lo que se sabe de un curso, listo para mostrar y descargar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entrada {
    pub nombre: String,
    pub periodo: String,
    #[serde(rename = "courseId")]
    pub course_id: String,
    #[serde(rename = "sectionId")]
    pub section_id: String,
    pub materiales: Vec<Material>,
    pub videos: Vec<Grabacion>,
    pub youtube: Vec<EnlaceYoutube>,
    pub tareas: Vec<Tarea>,
    /// La API falló y estos datos vienen del listado anterior, o están vacíos.
    pub error: bool,
}

impl Entrada {
    fn es_de(&self, curso: &Curso) -> bool {
        self.course_id == curso.course_id && self.section_id == curso.section_id
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listado {
    version: u32,
    pub fecha: String,
    pub cursos: Vec<Entrada>,
}

pub fn entrada_anterior<'a>(anteriores: &'a [Entrada], curso: &Curso) -> Option<&'a Entrada> {
    anteriores.iter().find(|e| e.es_de(curso))
}

/// Arma la entrada de un curso. Si alguna respuesta falló (`None`), conserva la anterior.
pub fn armar_entrada(
    curso: &Curso,
    contenido: Option<&Value>,
    zoom: Option<&Value>,
    anterior: Option<&Entrada>,
) -> Entrada {
    let base = Entrada {
        nombre: curso.nombre.clone(),
        periodo: etiqueta_periodo(&curso.periodo),
        course_id: curso.course_id.clone(),
        section_id: curso.section_id.clone(),
        materiales: Vec::new(),
        videos: Vec::new(),
        youtube: Vec::new(),
        tareas: Vec::new(),
        error: true,
    };
    let (Some(contenido), Some(zoom)) = (contenido, zoom) else {
        return anterior.map_or(base, |a| Entrada {
            error: true,
            ..a.clone()
        });
    };
    let elementos = elementos(contenido);
    Entrada {
        materiales: materiales(&elementos, anterior.map_or(&[], |a| &a.materiales)),
        videos: grabaciones(reuniones(zoom), anterior.map_or(&[], |a| &a.videos)),
        youtube: enlaces_youtube(&elementos),
        tareas: tareas(&elementos, curso),
        error: false,
        ..base
    }
}

impl Listado {
    /// Cierra un listado: marca las tareas nuevas respecto del anterior y le pone fecha.
    pub fn nuevo(mut cursos: Vec<Entrada>, anterior: Option<&Self>, ahora: NaiveDateTime) -> Self {
        let anteriores: Option<Vec<&Tarea>> = anterior
            .filter(|a| !a.cursos.is_empty())
            .map(|a| a.cursos.iter().flat_map(|c| &c.tareas).collect());
        marcar_vistas(
            cursos.iter_mut().flat_map(|c| &mut c.tareas),
            anteriores.as_deref(),
            ahora,
        );
        Self {
            version: VERSION,
            fecha: ahora.format("%Y-%m-%dT%H:%M").to_string(),
            cursos,
        }
    }

    /// Lee la caché. `None` si no existe, está dañada o es de otra versión.
    pub fn cargar(ruta: &Path) -> Option<Self> {
        let listado: Self = serde_json::from_slice(&fs::read(ruta).ok()?).ok()?;
        (listado.version == VERSION).then_some(listado)
    }

    /// Guarda la caché sin dejarla a medias si se corta la escritura.
    pub fn guardar(&self, ruta: &Path) -> io::Result<()> {
        if let Some(carpeta) = ruta.parent() {
            fs::create_dir_all(carpeta)?;
        }
        let temporal = ruta.with_extension("tmp");
        fs::write(&temporal, serde_json::to_vec(self)?)?;
        fs::rename(&temporal, ruta)
    }
}
