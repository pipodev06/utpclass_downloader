//! Nombres en disco. Deben salir idénticos a los de la v2.0.1: si cambian, se vuelve a bajar todo.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use percent_encoding::percent_decode_str;
use regex::Regex;
use url::Url;

const LARGO_MAXIMO: usize = 120;
/// Largo de `S05_`, el prefijo histórico que cuenta para el recorte y luego se quita.
const LARGO_PREFIJO: usize = 4;

pub const HOSTS_ARCHIVOS: &[&str] = &[".amazonaws.com"];
pub const HOSTS_ZOOM: &[&str] = &[".zoom.us"];

/// Compila un patrón fijo del código.
pub(super) fn patron(texto: &str) -> Regex {
    Regex::new(texto).expect("los patrones son constantes y las pruebas los compilan")
}

/// Convierte un título en un nombre válido en Windows, de 120 caracteres como máximo.
pub fn sanitizar(nombre: &str) -> String {
    static CONTROLES: LazyLock<Regex> = LazyLock::new(|| patron(r"\s*[\x00-\x1f]+\s*"));

    let limpio = CONTROLES
        .replace_all(nombre, " ")
        .replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_");
    let recortado: String = limpio.trim().chars().take(LARGO_MAXIMO).collect();
    if recortado.trim_matches([' ', '.']).is_empty() || es_reservado(&recortado) {
        return format!("_{recortado}");
    }
    recortado
}

fn es_reservado(nombre: &str) -> bool {
    let raiz = nombre
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_uppercase();
    match raiz.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" => true,
        _ => ["COM", "LPT"].iter().any(|puerto| {
            raiz.strip_prefix(puerto)
                .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
        }),
    }
}

pub fn carpeta_semana(semana: u32) -> String {
    if semana == 0 {
        "General".to_owned()
    } else {
        format!("Semana {semana:02}")
    }
}

/// Saca el número de un texto como «Semana 12»; 0 si no lo trae.
pub fn semana_de_texto(texto: &str) -> u32 {
    static SEMANA: LazyLock<Regex> = LazyLock::new(|| patron(r"(?i)semana\s*([0-9]{1,2})"));
    SEMANA
        .captures(texto)
        .and_then(|c| c[1].parse().ok())
        .unwrap_or(0)
}

/// Quita los emojis y símbolos con los que empiezan algunos títulos.
pub fn limpiar_titulo(titulo: &str) -> String {
    static PREFIJO: LazyLock<Regex> = LazyLock::new(|| patron(r"^[^\p{L}\p{N}_(¿¡]+"));
    PREFIJO.replace(titulo, "").trim().to_owned()
}

/// `true` si es `https` y el host termina en uno de los permitidos.
pub fn url_permitida(url: &str, hosts: &[&str]) -> bool {
    Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str()
                .is_some_and(|host| hosts.iter().any(|permitido| host.ends_with(permitido)))
    })
}

pub fn sin_consulta(url: &str) -> &str {
    url.split('?').next().unwrap_or_default()
}

fn decodificar(texto: &str) -> String {
    percent_decode_str(texto).decode_utf8_lossy().into_owned()
}

/// Separa el último tramo de una ruta en nombre y extensión (con punto).
fn partir_extension(ruta: &str) -> (&str, &str) {
    let nombre = ruta.trim_end_matches(['/', '\\']);
    let nombre = nombre.rsplit(['/', '\\']).next().unwrap_or_default();
    match nombre.rfind('.') {
        Some(i) if i > 0 && i + 1 < nombre.len() => nombre.split_at(i),
        _ => (nombre, ""),
    }
}

/// Extensión en minúsculas y con punto; vacía si no tiene.
pub fn extension_de_url(url: &str) -> String {
    let ruta = decodificar(sin_consulta(url));
    partir_extension(&ruta).1.to_lowercase()
}

/// Nombre con el que se subió el archivo, sin extensión ni el sufijo que agrega S3 (`_WGZAGL`).
pub fn nombre_original(url: &str) -> String {
    static SUFIJO_S3: LazyLock<Regex> = LazyLock::new(|| patron(r"(?:_[A-Z0-9]{6})+$"));
    let tramo = sin_consulta(url).rsplit('/').next().unwrap_or_default();
    let base = decodificar(&decodificar(tramo)).replace('+', " ");
    SUFIJO_S3
        .replace(partir_extension(&base).0, "")
        .trim()
        .to_owned()
}

/// NTFS no distingue mayúsculas: esta clave dice si dos nombres son el mismo archivo.
fn clave(nombre: &str) -> String {
    nombre.to_lowercase().replace('ß', "ss")
}

/// Dónde va un archivo dentro de la carpeta del curso.
#[derive(Debug, Clone)]
pub enum Destino {
    Material { semana: u32, extension: String },
    Grabacion { semana: u32 },
}

impl Destino {
    fn ruta(&self, base: &str) -> String {
        match self {
            Self::Material { semana, extension } => {
                let nombre: String = base.chars().skip(LARGO_PREFIJO).collect();
                format!("{}/{}{extension}", carpeta_semana(*semana), nombre.trim())
            }
            Self::Grabacion { semana } => format!("{}/{base}", carpeta_semana(*semana)),
        }
    }
}

/// Archivo que todavía no tiene nombre definitivo.
#[derive(Debug, Clone)]
pub struct Candidato {
    pub url: String,
    base: String,
    destino: Destino,
}

impl Candidato {
    pub fn material(url: String, semana: u32, titulo: &str, extension: String) -> Self {
        Self {
            url,
            base: sanitizar(&format!("S{semana:02}_{titulo}")),
            destino: Destino::Material { semana, extension },
        }
    }

    pub fn grabacion(url: String, semana: u32, titulo: &str) -> Self {
        Self {
            url,
            base: sanitizar(titulo),
            destino: Destino::Grabacion { semana },
        }
    }
}

/// Reparte ` (2)`, ` (3)`… entre los nombres repetidos, sin contar la extensión.
#[derive(Default)]
struct Repetidos(HashMap<String, u32>);

impl Repetidos {
    fn siguiente(&mut self, base: &str) -> String {
        let usos = self.0.entry(clave(base)).or_insert(0);
        *usos += 1;
        if *usos == 1 {
            base.to_owned()
        } else {
            format!("{base} ({usos})")
        }
    }
}

fn sin_numero(archivo: &str) -> String {
    static NUMERO: LazyLock<Regex> =
        LazyLock::new(|| patron(r" \([0-9]+\)((?:\.[\p{L}\p{N}_]{1,5})?)$"));
    clave(&NUMERO.replace(archivo, "$1"))
}

/// Asigna un nombre a cada candidato, en orden. Una URL que ya estaba en el listado anterior
/// (`previos`: URL y archivo) conserva el suyo, salvo que haya cambiado su título o su semana.
pub fn nombres_estables<'a>(
    candidatos: &[Candidato],
    previos: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Vec<String> {
    let anteriores: HashMap<&str, &str> = previos
        .into_iter()
        .map(|(url, archivo)| (sin_consulta(url), archivo))
        .collect();
    let mut ocupados = HashSet::new();

    let heredados: Vec<Option<String>> = candidatos
        .iter()
        .map(|c| {
            let previo = *anteriores.get(sin_consulta(&c.url))?;
            let vigente = sin_numero(previo) == sin_numero(&c.destino.ruta(&c.base));
            (!previo.is_empty() && vigente && ocupados.insert(clave(previo)))
                .then(|| previo.to_owned())
        })
        .collect();

    let mut repetidos = Repetidos::default();
    candidatos
        .iter()
        .zip(heredados)
        .map(|(c, heredado)| {
            heredado.unwrap_or_else(|| {
                loop {
                    let nombre = c.destino.ruta(&repetidos.siguiente(&c.base));
                    if ocupados.insert(clave(&nombre)) {
                        break nombre;
                    }
                }
            })
        })
        .collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sanitiza_nombres() {
        for (entrada, esperado) in [
            ("Práctica 1", "Práctica 1"),
            ("línea\n  partida", "línea partida"),
            ("a/b:c*d?", "a_b_c_d_"),
            ("..", "_.."),
            ("", "_"),
            ("con", "_con"),
            ("COM1.txt", "_COM1.txt"),
            ("COM10", "COM10"),
        ] {
            assert_eq!(sanitizar(entrada), esperado, "entrada {entrada:?}");
        }
        assert_eq!(sanitizar(&"ñ".repeat(200)).chars().count(), 120);
    }

    #[test]
    fn el_prefijo_cuenta_en_el_recorte() {
        let c = Candidato::material("u".into(), 5, &"a".repeat(200), ".pdf".into());
        let nombre = nombres_estables(&[c], []).remove(0);
        assert_eq!(nombre, format!("Semana 05/{}.pdf", "a".repeat(116)));
    }

    #[test]
    fn numera_repetidos_sin_mirar_mayusculas_ni_extension() {
        let c = [
            Candidato::material("1".into(), 1, "Práctica", ".pdf".into()),
            Candidato::material("2".into(), 1, "PRÁCTICA", ".docx".into()),
            Candidato::material("3".into(), 2, "Práctica", ".pdf".into()),
        ];
        assert_eq!(
            nombres_estables(&c, []),
            [
                "Semana 01/Práctica.pdf",
                "Semana 01/PRÁCTICA (2).docx",
                "Semana 02/Práctica.pdf"
            ]
        );
    }

    #[test]
    fn las_grabaciones_se_numeran_en_todo_el_curso() {
        let c = [
            Candidato::grabacion("1".into(), 17, "CÁLCULO"),
            Candidato::grabacion("2".into(), 10, "CÁLCULO"),
        ];
        assert_eq!(
            nombres_estables(&c, []),
            ["Semana 17/CÁLCULO", "Semana 10/CÁLCULO (2)"]
        );
    }

    #[test]
    fn conserva_el_nombre_aunque_cambie_el_orden() {
        let c = [
            Candidato::material("https://x/b?firma=2".into(), 1, "Guía", ".pdf".into()),
            Candidato::material("https://x/a".into(), 1, "Guía", ".pdf".into()),
            Candidato::material("https://x/c".into(), 1, "Guía", ".pdf".into()),
        ];
        let previos = [
            ("https://x/a?firma=1", "Semana 01/Guía.pdf"),
            ("https://x/b", "Semana 01/Guía (2).pdf"),
        ];
        assert_eq!(
            nombres_estables(&c, previos),
            [
                "Semana 01/Guía (2).pdf",
                "Semana 01/Guía.pdf",
                "Semana 01/Guía (3).pdf"
            ]
        );
    }

    #[test]
    fn cambia_el_nombre_si_cambia_la_semana() {
        let c = [Candidato::material("a".into(), 2, "Guía", ".pdf".into())];
        assert_eq!(
            nombres_estables(&c, [("a", "Semana 01/Guía.pdf")]),
            ["Semana 02/Guía.pdf"]
        );
    }

    #[test]
    fn solo_acepta_https_y_hosts_permitidos() {
        for (url, esperado) in [
            ("https://b.s3.amazonaws.com/a.pdf", true),
            ("http://b.s3.amazonaws.com/a.pdf", false),
            ("https://amazonaws.com.malo.pe/a.pdf", false),
            ("https://malo.pe/?x=.amazonaws.com", false),
            ("https://u@malo.pe#.amazonaws.com", false),
            ("", false),
        ] {
            assert_eq!(url_permitida(url, HOSTS_ARCHIVOS), esperado, "url {url:?}");
        }
    }

    #[test]
    fn recupera_el_nombre_original() {
        for (url, esperado) in [
            (
                "https://x/DCI_PPT_Integral%20impropia_24C2A_QYKRUI.pdf",
                "DCI_PPT_Integral impropia_24C2A",
            ),
            (
                "https://x/Semana%2B01%2B-%2BGu%25C3%25ADa_ABC123.pdf?f=1",
                "Semana 01 - Guía",
            ),
        ] {
            assert_eq!(nombre_original(url), esperado);
        }
    }

    #[test]
    fn limpia_emojis_con_selector_de_variacion() {
        assert_eq!(limpiar_titulo("⚠\u{fe0f} Aviso"), "Aviso");
        assert_eq!(limpiar_titulo("📝 ¿Qué es?"), "¿Qué es?");
        assert_eq!(limpiar_titulo("🔴 (PC1) Examen"), "(PC1) Examen");
    }
}
