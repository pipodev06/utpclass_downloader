pub mod ajustes;
pub mod navegador;
pub mod nucleo;
mod ordenes;
pub mod portal;
mod recuerdo;
pub mod sesion;

use tauri::Manager;

/// Arranca la ventana principal.
pub fn run() {
    let resultado = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let rutas = app.path();
            let aplicacion = ordenes::Aplicacion::nueva(
                rutas.app_local_data_dir()?,
                &rutas.local_data_dir()?.join("UTP Class Downloader"),
            );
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
        ])
        .run(tauri::generate_context!());
    if let Err(error) = resultado {
        eprintln!("No se pudo iniciar la aplicación: {error}");
        std::process::exit(1);
    }
}
