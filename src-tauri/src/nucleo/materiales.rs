use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::contenido::{Elemento, lista, texto};
use super::nombres::{
    Candidato, HOSTS_ARCHIVOS, extension_de_url, limpiar_titulo, nombre_original, nombres_estables,
    patron, url_permitida,
};

const TIPOS_SIN_ARCHIVO: &[&str] = &[
    "HTML",
    "FORUM",
    "TASK",
    "QUIZ",
    "SURVEY",
    "URL",
    "TEXT",
    "LINK",
    "H5P",
    "HOMEWORK",
    "ZOOM",
    "EVALUATION",
    "MULTIMEDIA",
];
/// Lista blanca de lo que se baja: nada ejecutable, aunque venga de la UTP.
const EXTENSIONES: &[&str] = &[
    ".pdf", ".pptx", ".ppt", ".docx", ".doc", ".xlsx", ".xls", ".zip", ".rar", ".7z", ".mp4",
    ".m4v", ".mp3", ".png", ".jpg", ".jpeg",
];
/// Dentro de las lecturas no entran imágenes ni mp3: son banners y audios de Inglés.
const EXTENSIONES_LECTURA: &[&str] = &[
    ".pdf", ".docx", ".doc", ".pptx", ".ppt", ".xlsx", ".xls", ".mp4", ".m4v",
];

/// URL en un atributo HTML con comillas dobles, simples o sin comillas.
pub(super) const VALOR_URL: &str =
    r#"\s*=\s*(?:"(https?://[^"]+)"|'(https?://[^']+)'|(https?://[^\s"'<>]+))"#;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Material {
    /// Ruta relativa a la carpeta del curso, con `/`.
    pub archivo: String,
    pub url: String,
}

/// URLs que captura un patrón terminado en [`VALOR_URL`], sin entidades HTML.
pub(super) fn urls_en(patron: &Regex, html: &str) -> Vec<String> {
    patron
        .captures_iter(html)
        .filter_map(|c| c.iter().skip(1).flatten().next())
        .map(|m| html_escape::decode_html_entities(m.as_str()).into_owned())
        .collect()
}

fn urls_de_lectura(elemento: &Elemento) -> Vec<String> {
    static ENLACE: LazyLock<Regex> = LazyLock::new(|| {
        patron(&format!(
            r"(?i)<(?:a|source|video|embed)\b[^>]*?\b(?:href|src){VALOR_URL}"
        ))
    });
    let meta = elemento.metadatos();
    let formatos = lista(meta, "formats")
        .iter()
        .map(|f| html_escape::decode_html_entities(texto(f, "url")).into_owned());
    formatos
        .chain(urls_en(&ENLACE, texto(meta, "contentHtml")))
        .filter(|url| url_permitida(url, HOSTS_ARCHIVOS) && url.contains("upload-file-storage"))
        .collect()
}

/// Archivos descargables de un curso: primero los sueltos y después los de las lecturas.
pub fn materiales(elementos: &[Elemento], previos: &[Material]) -> Vec<Material> {
    let mut vistos = HashSet::new();
    let mut candidatos = Vec::new();

    for elemento in elementos {
        if TIPOS_SIN_ARCHIVO.contains(&elemento.tipo().as_str()) {
            continue;
        }
        let meta = elemento.metadatos();
        let url = ["url", "videoUrl", "fileUrl", "src", "link"]
            .iter()
            .map(|campo| texto(meta, campo))
            .find(|url| !url.is_empty())
            .unwrap_or_default();
        let extension = extension_de_url(url);
        if !url_permitida(url, HOSTS_ARCHIVOS)
            || !EXTENSIONES.contains(&extension.as_str())
            || !vistos.insert(url.to_owned())
        {
            continue;
        }
        let titulo = ["title", "name"]
            .iter()
            .map(|campo| elemento.campo(campo))
            .find(|titulo| !titulo.is_empty())
            .unwrap_or("archivo");
        candidatos.push(Candidato::material(
            url.to_owned(),
            elemento.semana,
            titulo,
            extension,
        ));
    }

    for elemento in elementos {
        if !matches!(elemento.tipo().as_str(), "HTML" | "MULTIMEDIA") {
            continue;
        }
        let mut titulo = limpiar_titulo(elemento.campo("title"));
        if titulo.is_empty() {
            titulo = "lectura".to_owned();
        }
        for url in urls_de_lectura(elemento) {
            let extension = extension_de_url(&url);
            if !EXTENSIONES_LECTURA.contains(&extension.as_str()) || !vistos.insert(url.clone()) {
                continue;
            }
            let titulo = format!("{titulo} - {}", nombre_original(&url));
            candidatos.push(Candidato::material(
                url,
                elemento.semana,
                &titulo,
                extension,
            ));
        }
    }

    let nombres = nombres_estables(
        &candidatos,
        previos.iter().map(|m| (m.url.as_str(), m.archivo.as_str())),
    );
    candidatos
        .into_iter()
        .zip(nombres)
        .map(|(c, archivo)| Material {
            archivo,
            url: c.url,
        })
        .collect()
}

#[cfg(test)]
mod pruebas {
    use super::super::contenido::elementos;
    use super::*;
    use serde_json::json;

    /// La v2.0.1 los omitía cuando venían sueltos; dentro de una lectura sí los bajaba.
    #[test]
    fn acepta_m4v_sueltos_y_rechaza_ejecutables() {
        let respuesta = json!({"data": {"unities": [{"themes": [{"weekNumber": 1, "contents": [
            {"type": "VIDEO", "title": "Clase", "metadata": {"url": "https://b.s3.amazonaws.com/a.m4v"}},
            {"type": "FILE", "title": "Malo", "metadata": {"url": "https://b.s3.amazonaws.com/a.exe"}},
        ]}]}]}});
        let archivos: Vec<_> = materiales(&elementos(&respuesta), &[])
            .into_iter()
            .map(|m| m.archivo)
            .collect();
        assert_eq!(archivos, ["Semana 01/Clase.m4v"]);
    }
}
