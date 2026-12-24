//! Prueba real de la API con la sesión que dejó guardada la app. Solo muestra cantidades.
//! Uso: `cargo run --example listar -- <carpeta de datos>`

use std::path::PathBuf;
use std::time::Instant;

use utpclass_downloader_lib::portal::{Avance, listar};
use utpclass_downloader_lib::sesion::{Almacen, Portal};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let datos = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("Falta la carpeta de datos")?;
    let almacen = Almacen::nuevo(&datos);
    let inicio = Instant::now();
    let listado = listar(
        &almacen,
        &Portal::utp(),
        None,
        None,
        |avance| match avance {
            Avance::VentanaAbierta => {
                println!("Completa el inicio de sesión en la ventana de Edge")
            }
            Avance::Cursos(cursos) => {
                println!("{} cursos ({:.1?})", cursos.len(), inicio.elapsed())
            }
            Avance::Curso(_) => {}
        },
    )
    .await?;
    let suma = |f: fn(&utpclass_downloader_lib::nucleo::listado::Entrada) -> usize| {
        listado.cursos.iter().map(f).sum::<usize>()
    };
    println!(
        "{} materiales, {} grabaciones, {} videos de YouTube, {} tareas, {} cursos con error ({:.1?})",
        suma(|c| c.materiales.len()),
        suma(|c| c.videos.len()),
        suma(|c| c.youtube.len()),
        suma(|c| c.tareas.len()),
        suma(|c| usize::from(c.error)),
        inicio.elapsed()
    );
    Ok(())
}
