//! Órdenes que la interfaz puede pedir. La contraseña entra por aquí, pero nunca sale.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::UNIX_EPOCH;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, Theme};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;
use url::Url;

use crate::ajustes::{Ajustes, Tema};
use crate::nucleo::listado::Listado;
use crate::nucleo::nombres::{HOSTS_ZOOM, url_permitida};
use crate::recuerdo;
use crate::sesion::{Almacen, Credenciales, ErrorSesion, Portal, Zoom};

type Resultado<T> = Result<T, String>;

pub struct Aplicacion {
    datos: PathBuf,
    /// Datos de la v2.0.1, solo de lectura.
    anterior: PathBuf,
    almacen: Almacen,
    ajustes: Mutex<Ajustes>,
    credenciales: Mutex<Option<Credenciales>>,
    /// El perfil de Edge admite un solo uso a la vez.
    turno: tokio::sync::Mutex<()>,
}

fn abrir<T>(cerrojo: &Mutex<T>) -> MutexGuard<'_, T> {
    cerrojo.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Aplicacion {
    pub fn nueva(datos: PathBuf, anterior: PathBuf) -> Self {
        Self {
            almacen: Almacen::nuevo(&datos),
            ajustes: Mutex::new(Ajustes::cargar(&datos, &anterior)),
            credenciales: Mutex::new(recuerdo::leer()),
            turno: tokio::sync::Mutex::new(()),
            datos,
            anterior,
        }
    }

    pub fn tema(&self) -> Tema {
        abrir(&self.ajustes).tema
    }

    fn cambiar_ajustes(&self, cambio: impl FnOnce(&mut Ajustes)) -> Resultado<Ajustes> {
        let mut ajustes = abrir(&self.ajustes);
        let mut nuevos = ajustes.clone();
        cambio(&mut nuevos);
        let nuevos = nuevos.corregidos();
        nuevos
            .guardar(&self.datos)
            .map_err(|e| format!("No se pudo guardar la configuración: {e}"))?;
        *ajustes = nuevos.clone();
        Ok(nuevos)
    }

    /// Las credenciales escritas o, si no se escribió la contraseña, las que ya se tenían.
    fn elegir(&self, usuario: &str, contrasena: &str) -> Result<Credenciales, ErrorSesion> {
        Credenciales::nuevas(usuario, contrasena)
            .or_else(|| {
                abrir(&self.credenciales)
                    .clone()
                    .filter(|c| contrasena.is_empty() && c.usuario() == usuario.trim())
            })
            .ok_or(ErrorSesion::FaltanDatos)
    }

    /// Si cambió la cuenta, borra la sesión de la anterior: sus cookies entrarían con ella.
    fn preparar(&self, credenciales: &Credenciales) -> Result<(), ErrorSesion> {
        let anterior = abrir(&self.ajustes).usuario.clone();
        if !anterior.is_empty() && anterior != credenciales.usuario() {
            self.almacen.cerrar()?;
        }
        Ok(())
    }

    fn aceptar(&self, credenciales: Credenciales, recordar: bool) -> Resultado<EstadoCuenta> {
        self.cambiar_ajustes(|a| a.usuario = credenciales.usuario().to_owned())?;
        let guardado = if recordar {
            recuerdo::guardar(&credenciales)
        } else {
            recuerdo::borrar()
        };
        *abrir(&self.credenciales) = Some(credenciales);
        guardado.map_err(|_| {
            "Se inició sesión, pero Windows no dejó cambiar la contraseña recordada".to_owned()
        })?;
        Ok(self.estado())
    }

    fn estado(&self) -> EstadoCuenta {
        let ajustes = abrir(&self.ajustes);
        let credenciales = abrir(&self.credenciales);
        EstadoCuenta {
            usuario: credenciales
                .as_ref()
                .map_or(ajustes.usuario.as_str(), Credenciales::usuario)
                .to_owned(),
            tiene_contrasena: credenciales.is_some(),
            recordada: recuerdo::leer().is_some(),
            portal_vence: self.almacen.guardada().map(|s| s.vence() * 1000),
            zoom_iniciado: self
                .almacen
                .zoom_iniciado()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .and_then(|d| i64::try_from(d.as_millis()).ok()),
        }
    }

    /// Una página que exige la sesión de Zoom: una grabación conocida o, si no hay, el perfil.
    fn prueba_de_zoom(&self) -> Url {
        [&self.datos, &self.anterior]
            .iter()
            .filter_map(|datos| Listado::cargar(&datos.join("cache").join("listado.json")))
            .flat_map(|listado| listado.cursos)
            .flat_map(|curso| curso.videos)
            .find(|v| url_permitida(&v.url, HOSTS_ZOOM))
            .and_then(|v| Url::parse(&v.url).ok())
            .unwrap_or_else(|| {
                Url::parse("https://utpvirtual.zoom.us/profile").expect("dirección fija y válida")
            })
    }
}

/// Fechas en milisegundos, como las usa JavaScript.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EstadoCuenta {
    usuario: String,
    tiene_contrasena: bool,
    recordada: bool,
    portal_vence: Option<i64>,
    zoom_iniciado: Option<i64>,
}

fn ocupado<E>(_: E) -> String {
    "Ya hay un inicio de sesión en curso".to_owned()
}

fn avisar_ventana(app: &AppHandle) {
    // Si la ventana ya se cerró, no hay a quién avisar.
    let _ = app.emit("ventana-abierta", ());
}

pub fn aplicar_tema(app: &AppHandle, tema: Tema) {
    app.set_theme(match tema {
        Tema::Windows => None,
        Tema::Claro => Some(Theme::Light),
        Tema::Oscuro => Some(Theme::Dark),
    });
}

#[tauri::command]
pub fn estado_cuenta(aplicacion: State<'_, Aplicacion>) -> EstadoCuenta {
    aplicacion.estado()
}

#[tauri::command]
pub async fn iniciar_sesion(
    app: AppHandle,
    aplicacion: State<'_, Aplicacion>,
    usuario: String,
    contrasena: String,
    recordar: bool,
) -> Resultado<EstadoCuenta> {
    let _turno = aplicacion.turno.try_lock().map_err(ocupado)?;
    let credenciales = async {
        let credenciales = aplicacion.elegir(&usuario, &contrasena)?;
        aplicacion.preparar(&credenciales)?;
        aplicacion
            .almacen
            .renovar(&Portal::utp(), Some(&credenciales), || avisar_ventana(&app))
            .await?;
        Ok(credenciales)
    }
    .await
    .map_err(|e: ErrorSesion| e.to_string())?;
    aplicacion.aceptar(credenciales, recordar)
}

#[tauri::command]
pub async fn iniciar_zoom(
    app: AppHandle,
    aplicacion: State<'_, Aplicacion>,
    usuario: String,
    contrasena: String,
    recordar: bool,
) -> Resultado<EstadoCuenta> {
    let _turno = aplicacion.turno.try_lock().map_err(ocupado)?;
    let credenciales = async {
        let credenciales = aplicacion.elegir(&usuario, &contrasena)?;
        aplicacion.preparar(&credenciales)?;
        let prueba = aplicacion.prueba_de_zoom();
        aplicacion
            .almacen
            .entrar_zoom(&Zoom::utp(), &prueba, Some(&credenciales), || {
                avisar_ventana(&app);
            })
            .await?;
        Ok(credenciales)
    }
    .await
    .map_err(|e: ErrorSesion| e.to_string())?;
    aplicacion.aceptar(credenciales, recordar)
}

/// Borra la contraseña recordada en Windows; la de esta ejecución sigue en memoria.
#[tauri::command]
pub fn olvidar_contrasena(aplicacion: State<'_, Aplicacion>) -> Resultado<EstadoCuenta> {
    recuerdo::borrar().map_err(|_| "Windows no dejó borrar la contraseña recordada".to_owned())?;
    Ok(aplicacion.estado())
}

#[tauri::command]
pub async fn cerrar_sesion(aplicacion: State<'_, Aplicacion>) -> Resultado<EstadoCuenta> {
    let _turno = aplicacion.turno.try_lock().map_err(ocupado)?;
    recuerdo::borrar().map_err(|_| "Windows no dejó borrar la contraseña recordada".to_owned())?;
    *abrir(&aplicacion.credenciales) = None;
    aplicacion
        .almacen
        .cerrar()
        .map_err(|e| format!("No se pudo borrar la sesión: {e}"))?;
    aplicacion.cambiar_ajustes(|a| a.usuario.clear())?;
    Ok(aplicacion.estado())
}

#[tauri::command]
pub fn leer_ajustes(aplicacion: State<'_, Aplicacion>) -> Ajustes {
    abrir(&aplicacion.ajustes).clone()
}

#[tauri::command]
pub fn guardar_ajustes(
    app: AppHandle,
    aplicacion: State<'_, Aplicacion>,
    paralelo: u8,
    tema: Tema,
) -> Resultado<Ajustes> {
    let ajustes = aplicacion.cambiar_ajustes(|a| {
        a.paralelo = paralelo;
        a.tema = tema;
    })?;
    aplicar_tema(&app, tema);
    Ok(ajustes)
}

/// Pide la carpeta con el diálogo de Windows. Sin cambios si se cancela.
#[tauri::command]
pub async fn elegir_carpeta(
    app: AppHandle,
    aplicacion: State<'_, Aplicacion>,
) -> Resultado<Ajustes> {
    let actual = abrir(&aplicacion.ajustes).carpeta.clone();
    let (aviso, respuesta) = oneshot::channel();
    let mut dialogo = app.dialog().file().set_directory(&actual);
    if let Some(ventana) = app.get_webview_window("main") {
        dialogo = dialogo.set_parent(&ventana);
    }
    dialogo.pick_folder(move |elegida| {
        let _ = aviso.send(elegida);
    });
    let elegida = respuesta
        .await
        .ok()
        .flatten()
        .and_then(|c| c.into_path().ok());
    aplicacion.cambiar_ajustes(|a| {
        if let Some(carpeta) = elegida.filter(|c| Path::is_absolute(c)) {
            a.carpeta = carpeta;
        }
    })
}
