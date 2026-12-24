//! Compara el núcleo con resultados de la v2.0.1 (Python) sobre datos inventados.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;
use utpclass_downloader_lib::nucleo::contenido::Curso;
use utpclass_downloader_lib::nucleo::disco::estado_en_disco;
use utpclass_downloader_lib::nucleo::listado::{Entrada, Listado, armar_entrada};

#[derive(Deserialize)]
struct Caso {
    contenido: Value,
    zoom: Value,
    anterior: Option<Entrada>,
    esperado: Entrada,
}

#[test]
fn coincide_con_la_version_anterior() {
    // UTP_REFERENCIA permite correr un juego más grande sin guardarlo en el repositorio.
    let ruta = std::env::var_os("UTP_REFERENCIA").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/referencia.json"),
        PathBuf::from,
    );
    let casos: Vec<Caso> = serde_json::from_slice(&std::fs::read(ruta).unwrap()).unwrap();
    assert!(!casos.is_empty());
    for (i, caso) in casos.iter().enumerate() {
        let curso = Curso {
            nombre: "Curso".into(),
            course_id: "c".into(),
            section_id: "s".into(),
            periodo: "2263".into(),
        };
        let entrada = armar_entrada(
            &curso,
            Some(&caso.contenido),
            Some(&caso.zoom),
            caso.anterior.as_ref(),
        );
        assert_eq!(entrada, caso.esperado, "caso {i}");
    }
}

/// Lee la caché y la carpeta de descargas de la v2.0.1 de este equipo, sin modificar nada.
#[test]
#[ignore = "necesita la v2.0.1 instalada con un listado guardado"]
fn lee_la_cache_de_la_version_anterior() {
    let datos =
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("UTP Class Downloader");
    let listado = Listado::cargar(&datos.join("cache/listado.json")).expect("caché legible");
    let config: Value =
        serde_json::from_slice(&std::fs::read(datos.join("config.json")).unwrap()).unwrap();
    let base = Path::new(config["base_dir"].as_str().unwrap());
    let (mut materiales, mut videos, mut no_disponibles) = (0, 0, 0);
    for curso in &listado.cursos {
        let estado = estado_en_disco(base, curso);
        materiales += estado.materiales;
        videos += estado.videos;
        no_disponibles += estado.videos_no_disponibles;
    }
    println!(
        "RUST {} {materiales} {videos} {no_disponibles}",
        listado.cursos.len()
    );
}
