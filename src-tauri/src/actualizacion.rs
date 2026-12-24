//! Actualizaciones desde GitHub. Solo se instala lo firmado con la clave de la app.

use tauri::AppHandle;
use tauri_plugin_updater::{Error, Update, UpdaterExt};

use crate::ordenes::Resultado;

async fn buscar(app: &AppHandle) -> Resultado<Option<Update>> {
    let busqueda = async { app.updater()?.check().await };
    match busqueda.await {
        // Todavía no se publicó ninguna versión.
        Err(Error::ReleaseNotFound) => Ok(None),
        otro => {
            otro.map_err(|_| "No se pudo buscar actualizaciones. Revisa tu conexión".to_owned())
        }
    }
}

/// Número de la versión nueva, si la hay.
#[tauri::command]
pub async fn buscar_actualizacion(app: AppHandle) -> Resultado<Option<String>> {
    Ok(buscar(&app).await?.map(|a| a.version))
}

/// Descarga e instala la versión nueva. En Windows, el instalador cierra la app y la vuelve a abrir.
#[tauri::command]
pub async fn instalar_actualizacion(app: AppHandle) -> Resultado<()> {
    let Some(actualizacion) = buscar(&app).await? else {
        return Ok(());
    };
    actualizacion
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|_| "No se pudo instalar la actualización. Vuelve a intentarlo".to_owned())
}
