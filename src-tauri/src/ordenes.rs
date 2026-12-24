//! Estado de la app y órdenes de Configuración. La contraseña entra por aquí, pero nunca sale.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::UNIX_EPOCH;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, Theme};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

use crate::ajustes::{Ajustes, Tema};
use crate::descargas::Descargas;
use crate::nucleo::listado::Listado;
use crate::recuerdo;
use crate::sesion::{Almacen, Credenciales, ErrorSesion, Portal, Zoom};

pub(crate) type Resultado<T> = Result<T, String>;

pub struct Aplicacion {
    datos: PathBuf,
    /// Datos de la v2.0.1, solo de lectura.
    anterior: PathBuf,
    pub(crate) almacen: Almacen,
    pub(crate) descargas: Arc<Descargas>,
    listado: Mutex<Option<Arc<Listado>>>,
    pub(crate) leyendo: tokio::sync::Mutex<()>,
    ajustes: Mutex<Ajustes>,
    credenciales: Mutex<Option<Credenciales>>,
}

fn ruta_listado(datos: &Path) -> PathBuf {
    datos.join("cache").join("listado.json")
}

fn abrir<T>(cerrojo: &Mutex<T>) -> MutexGuard<'_, T> {
    cerrojo.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Aplicacion {
    /// `anterior`: datos de la v2.0.1, solo de lectura.
    pub fn nueva(
        datos: PathBuf,
        anterior: PathBuf,
        almacen: Almacen,
        descargas: Arc<Descargas>,
    ) -> Self {
        Self {
            almacen,
            descargas,
            listado: Mutex::new(Listado::cargar(&ruta_listado(&datos)).map(Arc::new)),
            leyendo: tokio::sync::Mutex::new(()),
            ajustes: Mutex::new(Ajustes::cargar(&datos, &anterior)),
            credenciales: Mutex::new(recuerdo::leer()),
            datos,
            anterior,
        }
    }

    pub fn tema(&self) -> Tema {
        abrir(&self.ajustes).tema
    }

    pub(crate) fn ajustes(&self) -> Ajustes {
        abrir(&self.ajustes).clone()
    }

    pub(crate) fn credenciales(&self) -> Option<Credenciales> {
        abrir(&self.credenciales).clone()
    }

    pub(crate) fn listado(&self) -> Option<Arc<Listado>> {
        abrir(&self.listado).clone()
    }

    /// El listado del que se heredan los nombres; la primera vez, el de la v2.0.1.
    pub(crate) fn listado_anterior(&self) -> Option<Arc<Listado>> {
        self.listado()
            .or_else(|| Listado::cargar(&ruta_listado(&self.anterior)).map(Arc::new))
    }

    pub(crate) fn cambiar_listado(&self, listado: Arc<Listado>) -> Resultado<()> {
        let guardado = listado.guardar(&ruta_listado(&self.datos));
        *abrir(&self.listado) = Some(listado);
        guardado
            .map_err(|e| format!("Se leyeron los cursos, pero no se pudo guardar la lista: {e}"))
    }

    /// Borra la sesión y la lista de cursos de la cuenta.
    fn olvidar_cuenta(&self) -> Result<(), ErrorSesion> {
        self.almacen.cerrar()?;
        *abrir(&self.listado) = None;
        match std::fs::remove_file(ruta_listado(&self.datos)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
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
            self.olvidar_cuenta()?;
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

pub(crate) fn avisar_ventana(app: &AppHandle) {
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
    let credenciales = async {
        let credenciales = aplicacion.elegir(&usuario, &contrasena)?;
        aplicacion.preparar(&credenciales)?;
        let zoom = Zoom::utp();
        aplicacion
            .almacen
            .entrar_zoom(&zoom, &zoom.sso, Some(&credenciales), || {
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
    aplicacion
        .olvidar_cuenta()
        .map_err(|e| format!("No se pudo cerrar la sesión: {e}"))?;
    recuerdo::borrar().map_err(|_| "Windows no dejó borrar la contraseña recordada".to_owned())?;
    *abrir(&aplicacion.credenciales) = None;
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
    aplicacion.descargas.cambiar_paralelo(ajustes.paralelo);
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
