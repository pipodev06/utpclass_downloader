pub mod ajustes;
mod cursos;
pub mod descargas;
pub mod navegador;
pub mod nucleo;
mod ordenes;
pub mod portal;
mod recuerdo;
pub mod sesion;

use std::sync::Arc;

use tauri::{Emitter, Manager};

use descargas::Descargas;
use sesion::Almacen;

/// Arranca la ventana principal.
pub fn run() {
    let resultado = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let rutas = app.path();
            let datos = rutas.app_local_data_dir()?;
            let anterior = rutas.local_data_dir()?.join("UTP Class Downloader");
            let almacen = Almacen::nuevo(&datos);
            let (avance, ventana) = (app.handle().clone(), app.handle().clone());
            let descargas = Descargas::nuevas(
                almacen.clone(),
                move |trabajos| {
                    // Si la ventana ya se cerró, no hay a quién avisar.
                    let _ = avance.emit("descargas", trabajos);
                },
                move |()| ordenes::avisar_ventana(&ventana),
            )?;
            tauri::async_runtime::spawn(Arc::clone(&descargas).informar());
            let aplicacion = ordenes::Aplicacion::nueva(datos, anterior, almacen, descargas);
            ordenes::aplicar_tema(app.handle(), aplicacion.tema());
            app.manage(aplicacion);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ordenes::estado_cuenta,
            ordenes::iniciar_sesion,
            ordenes::iniciar_zoom,
            ordenes::olvidar_contrasena,
            ordenes::cerrar_sesion,
            ordenes::leer_ajustes,
            ordenes::guardar_ajustes,
            ordenes::elegir_carpeta,
            cursos::ver_cursos,
            cursos::leer_cursos,
            cursos::descargar,
            cursos::ver_descargas,
            cursos::detener_descargas,
            cursos::reintentar_descargas,
            cursos::limpiar_descargas,
            cursos::abrir_carpeta,
            cursos::abrir_tarea,
        ])
        .run(tauri::generate_context!());
    if let Err(error) = resultado {
        eprintln!("No se pudo iniciar la aplicación: {error}");
        std::process::exit(1);
    }
}
