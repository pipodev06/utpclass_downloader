pub mod navegador;
pub mod nucleo;
pub mod portal;
pub mod sesion;

/// Arranca la ventana principal.
pub fn run() {
    let resultado = tauri::Builder::default().run(tauri::generate_context!());
    if let Err(error) = resultado {
        eprintln!("No se pudo iniciar la aplicación: {error}");
        std::process::exit(1);
    }
}
