use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::contenido::{Elemento, texto};
use super::materiales::{VALOR_URL, urls_en};
use super::nombres::{carpeta_semana, patron};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnlaceYoutube {
    pub semana: u32,
    pub titulo: String,
    pub url: String,
}

/// Videos de YouTube de un curso, cada uno una sola vez.
pub fn enlaces_youtube(elementos: &[Elemento]) -> Vec<EnlaceYoutube> {
    static ATRIBUTO: LazyLock<Regex> =
        LazyLock::new(|| patron(&format!(r"(?i)\b(?:href|src){VALOR_URL}")));
    static SITIO: LazyLock<Regex> =
        LazyLock::new(|| patron(r"(?i)^https?://(?:www\.)?(?:youtube\.com|youtu\.be)/"));
    static ID: LazyLock<Regex> =
        LazyLock::new(|| patron(r"(?:embed/|watch\?v=|youtu\.be/|shorts/)([A-Za-z0-9_-]{11})"));

    let mut vistos = HashSet::new();
    let mut enlaces = Vec::new();
    for elemento in elementos {
        let meta = elemento.metadatos();
        let html = format!(
            "{} href=\"{}\"",
            texto(meta, "contentHtml"),
            texto(meta, "url")
        );
        for url in urls_en(&ATRIBUTO, &html) {
            if !SITIO.is_match(&url) {
                continue;
            }
            let Some(id) = ID.captures(&url).map(|c| c[1].to_owned()) else {
                continue;
            };
            let url = format!("https://www.youtube.com/watch?v={id}");
            if vistos.insert(id) {
                enlaces.push(EnlaceYoutube {
                    semana: elemento.semana,
                    titulo: elemento.campo("title").trim().to_owned(),
                    url,
                });
            }
        }
    }
    enlaces
}

/// Página `youtube.html` de un curso, con los enlaces agrupados por semana.
pub fn pagina_youtube(curso: &str, enlaces: &[EnlaceYoutube]) -> String {
    let curso = html_escape::encode_text(curso);
    let mut pagina = format!(
        "<!doctype html><html lang=\"es\"><meta charset=\"utf-8\"><title>YouTube — {curso}</title>\
         <style>:root{{color-scheme:light dark}}body{{font:15px system-ui,sans-serif;\
         max-width:760px;margin:32px auto;padding:0 16px}}h1{{font-size:20px}}\
         h2{{font-size:15px;margin-top:24px}}</style><h1>{curso} — videos de YouTube</h1>"
    );
    let mut ordenados: Vec<_> = enlaces.iter().collect();
    ordenados.sort_by_key(|e| e.semana);
    let mut semana_actual = None;
    for enlace in ordenados {
        if semana_actual != Some(enlace.semana) {
            semana_actual = Some(enlace.semana);
            let semana = match enlace.semana {
                0 => carpeta_semana(0),
                n => format!("Semana {n}"),
            };
            // Escribir en un String no falla.
            let _ = write!(pagina, "<h2>{semana}</h2>");
        }
        let titulo = if enlace.titulo.is_empty() {
            &enlace.url
        } else {
            &enlace.titulo
        };
        let _ = write!(
            pagina,
            "<p><a href=\"{}\" target=\"_blank\" rel=\"noreferrer\">{}</a></p>",
            html_escape::encode_double_quoted_attribute(&enlace.url),
            html_escape::encode_text(titulo)
        );
    }
    pagina
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_pagina_escapa_los_titulos() {
        let enlace = EnlaceYoutube {
            semana: 0,
            titulo: "<script>x</script>".into(),
            url: "https://www.youtube.com/watch?v=abcdefghijk".into(),
        };
        let pagina = pagina_youtube("A & B", &[enlace]);
        assert!(!pagina.contains("<script>"));
        assert!(pagina.contains("A &amp; B") && pagina.contains("<h2>General</h2>"));
    }
}
