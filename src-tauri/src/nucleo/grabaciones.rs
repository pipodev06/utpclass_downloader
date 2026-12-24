use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::contenido::texto;
use super::nombres::{Candidato, HOSTS_ZOOM, nombres_estables, semana_de_texto, url_permitida};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grabacion {
    pub titulo: String,
    /// Ruta relativa a la carpeta del curso, con `/` y sin extensión: también nombra las marcas.
    pub archivo: String,
    pub url: String,
}

/// Grabaciones de Zoom de un curso, con un nombre único en todo el curso.
pub fn grabaciones(reuniones: &[Value], previas: &[Grabacion]) -> Vec<Grabacion> {
    let (titulos, candidatos): (Vec<_>, Vec<_>) = reuniones
        .iter()
        .filter(|r| url_permitida(texto(r, "playUrl"), HOSTS_ZOOM))
        .map(|r| {
            let titulo = match texto(r, "title") {
                "" => "sin_titulo",
                titulo => titulo,
            };
            let semana = match semana_de_texto(texto(r, "weekNumber")) {
                0 => semana_de_texto(titulo),
                semana => semana,
            };
            let url = texto(r, "playUrl").to_owned();
            (titulo.to_owned(), Candidato::grabacion(url, semana, titulo))
        })
        .unzip();

    let nombres = nombres_estables(
        &candidatos,
        previas.iter().map(|g| (g.url.as_str(), g.archivo.as_str())),
    );
    titulos
        .into_iter()
        .zip(nombres)
        .zip(candidatos)
        .map(|((titulo, archivo), c)| Grabacion {
            titulo,
            archivo,
            url: c.url,
        })
        .collect()
}
