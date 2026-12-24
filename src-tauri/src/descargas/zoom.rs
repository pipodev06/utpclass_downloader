//! Descarga de grabaciones: Zoom solo entrega el archivo al botón de su propia página.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use serde_json::Value;
use tokio::sync::Mutex;
use tokio::sync::broadcast::{Receiver, error::RecvError};
use tokio::time::{Instant, sleep, timeout_at};

use super::archivo::de_disco;
use super::{Fallo, Pedido};
use crate::navegador::{ErrorNavegador, Evento, Navegador, Pestana};
use crate::nucleo::disco::marcar_de_internet;
use crate::nucleo::nombres::{HOSTS_ZOOM, url_permitida};
use crate::sesion::{Almacen, Credenciales, ErrorSesion, Turno, Zoom};

const REVISION: Duration = Duration::from_millis(500);
/// Cuánto puede tardar la página en mostrar el botón, y la descarga en empezar tras pulsarlo.
const ESPERA_PAGINA: Duration = Duration::from_secs(60);
const ESPERA_INICIO: Duration = Duration::from_secs(180);
const ESPERA_AVANCE: Duration = Duration::from_secs(120);
const ESPERA_REINTENTO: Duration = Duration::from_secs(5);
/// Grabaciones seguidas que piden login para dar la sesión por vencida.
const INSISTENCIAS: u8 = 3;

/// Pulsa el botón de descarga, una sola vez por página, y dice qué encontró.
const PULSAR: &str = r#"(() => {
const visible = (e) => e.getClientRects().length > 0;
if (window.pulsadoPorLaApp) return 'pulsado';
const boton = ['a[download]', "[data-testid='download-btn']", '.recording-download-btn',
  "button[aria-label*='Download']"].flatMap((s) => [...document.querySelectorAll(s)]).find(visible)
  ?? [...document.querySelectorAll('a, button')].find((e) =>
    /^(download|descargar)\s*\(/i.test((e.textContent || '').trim()) && visible(e));
if (boton) {
  window.pulsadoPorLaApp = true;
  boton.click();
  return 'pulsado';
}
const texto = (document.body?.innerText || '').toLowerCase();
const borrada = /esta grabación no existe|recording does not exist|no longer available|ya no está disponible|has been deleted|\b3[.,]301\b/;
return !document.querySelector('video') && borrada.test(texto) ? 'borrada' : '';
})()"#;

/// Edge abierto con la sesión de Zoom, compartido por todas las grabaciones.
pub(super) struct SesionZoom {
    navegador: Navegador,
    zoom: Zoom,
    temporal: PathBuf,
    /// Las descargas empiezan de a una: el aviso de Edge no dice de qué pestaña viene.
    arranque: Mutex<()>,
    piden_login: AtomicU8,
    _turno: Turno,
}

impl SesionZoom {
    pub(super) async fn abrir(
        almacen: &Almacen,
        credenciales: Option<&Credenciales>,
        temporal: &Path,
        avisar_ventana: impl FnOnce(),
    ) -> Result<Self, ErrorSesion> {
        // Edge corta las descargas si la ruta mezcla `/` y `\`.
        let temporal = std::path::absolute(temporal)?;
        let zoom = Zoom::utp();
        almacen
            .entrar_zoom(&zoom, &zoom.sso, credenciales, avisar_ventana)
            .await?;
        let (navegador, turno) = almacen.abrir_navegador().await?;
        // Restos de una descarga que se cortó con la app cerrada.
        let _ = std::fs::remove_dir_all(&temporal);
        std::fs::create_dir_all(&temporal)?;
        navegador.recibir_descargas(&temporal).await?;
        Ok(Self {
            navegador,
            zoom,
            temporal,
            arranque: Mutex::default(),
            piden_login: AtomicU8::new(0),
            _turno: turno,
        })
    }

    pub(super) async fn cerrar(self) {
        self.navegador.cerrar().await;
        let _ = std::fs::remove_dir_all(&self.temporal);
    }

    /// Varias grabaciones seguidas pidieron iniciar sesión.
    pub(super) fn insiste(&self) -> bool {
        self.piden_login.load(Ordering::Relaxed) >= INSISTENCIAS
    }

    pub(super) async fn bajar(
        &self,
        pedido: &Pedido,
        avance: &impl Fn(u64, Option<u64>),
    ) -> Result<(), Fallo> {
        if !url_permitida(&pedido.url, HOSTS_ZOOM) {
            return Err(Fallo::Definitivo("El enlace no es de Zoom".to_owned()));
        }
        let mut resultado = self.intentar(pedido, avance).await;
        if matches!(resultado, Err(Fallo::Temporal(_))) {
            sleep(ESPERA_REINTENTO).await;
            resultado = self.intentar(pedido, avance).await;
        }
        match &resultado {
            Ok(()) => self.piden_login.store(0, Ordering::Relaxed),
            Err(Fallo::PideLogin) => {
                self.piden_login.fetch_add(1, Ordering::Relaxed);
            }
            Err(Fallo::NoDisponible) => {
                // La marca evita volver a buscarla; es la misma que usaba la v2.0.1.
                let marca = pedido.destino.with_extension("skip");
                if let Some(carpeta) = marca.parent() {
                    std::fs::create_dir_all(carpeta).map_err(|e| de_disco(&e))?;
                }
                std::fs::write(marca, []).map_err(|e| de_disco(&e))?;
            }
            Err(_) => {}
        }
        resultado
    }

    async fn intentar(
        &self,
        pedido: &Pedido,
        avance: &impl Fn(u64, Option<u64>),
    ) -> Result<(), Fallo> {
        let turno = self.arranque.lock().await;
        let mut avisos = self.navegador.avisos().map_err(de_edge)?;
        let pestana = self.navegador.pestana_nueva().await.map_err(de_edge)?;
        let inicio = self.empezar(&pestana, &mut avisos, &pedido.url).await;
        let resultado = match inicio {
            Ok(id) => {
                drop(turno);
                let bajada = self.temporal.join(&id);
                let fin = seguir(&mut avisos, &id, avance).await;
                fin.and_then(|()| guardar(&bajada, pedido))
                    .inspect_err(|_| {
                        let _ = std::fs::remove_file(&bajada);
                    })
            }
            Err(fallo) => Err(fallo),
        };
        pestana.cerrar().await;
        resultado
    }

    /// Abre la grabación, pulsa descargar y devuelve el identificador de la descarga.
    async fn empezar(
        &self,
        pestana: &Pestana,
        avisos: &mut Receiver<Evento>,
        url: &str,
    ) -> Result<String, Fallo> {
        pestana.ir(url).await.map_err(de_edge)?;
        let inicio = Instant::now();
        let mut limite = inicio + ESPERA_PAGINA;
        let mut pulsado = false;
        while Instant::now() < limite {
            let revision = Instant::now() + REVISION;
            while let Ok(aviso) = timeout_at(revision, siguiente(avisos)).await {
                let aviso = aviso?;
                if aviso.metodo == "Browser.downloadWillBegin"
                    && let Some(id) = aviso.datos["guid"].as_str()
                {
                    return Ok(id.to_owned());
                }
            }
            let direccion = pestana.mirar("location.href").await.map_err(de_edge)?;
            let direccion = direccion.as_str().unwrap_or_default();
            if self.zoom.pide_login(direccion) || self.zoom.es_microsoft(direccion) {
                return Err(Fallo::PideLogin);
            }
            if !url_permitida(direccion, HOSTS_ZOOM) {
                continue;
            }
            match pestana.mirar(PULSAR).await.map_err(de_edge)?.as_str() {
                Some("pulsado") if !pulsado => {
                    pulsado = true;
                    limite = Instant::now() + ESPERA_INICIO;
                }
                Some("borrada") => return Err(Fallo::NoDisponible),
                _ => {}
            }
        }
        Err(Fallo::Temporal(
            if pulsado {
                "Zoom no empezó la descarga"
            } else {
                "Zoom no mostró el botón para descargarla"
            }
            .to_owned(),
        ))
    }
}

fn de_edge(error: ErrorNavegador) -> Fallo {
    match error {
        ErrorNavegador::Cerrado => Fallo::Definitivo(error.to_string()),
        otro => Fallo::Temporal(otro.to_string()),
    }
}

async fn siguiente(avisos: &mut Receiver<Evento>) -> Result<Evento, Fallo> {
    loop {
        match avisos.recv().await {
            Ok(aviso) => return Ok(aviso),
            // Se perdieron avisos de avance; los que siguen bastan.
            Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => return Err(de_edge(ErrorNavegador::Cerrado)),
        }
    }
}

fn bytes(valor: &Value) -> u64 {
    // Llegan como número con decimales.
    valor.as_f64().unwrap_or_default() as u64
}

async fn seguir(
    avisos: &mut Receiver<Evento>,
    id: &str,
    avance: &impl Fn(u64, Option<u64>),
) -> Result<(), Fallo> {
    let mut recibidos = 0;
    let mut limite = Instant::now() + ESPERA_AVANCE;
    loop {
        let aviso = timeout_at(limite, siguiente(avisos))
            .await
            .map_err(|_| Fallo::Temporal("Zoom dejó de enviar el video".to_owned()))??;
        if aviso.metodo != "Browser.downloadProgress" || aviso.datos["guid"] != id {
            continue;
        }
        let ahora = bytes(&aviso.datos["receivedBytes"]);
        if ahora > recibidos {
            recibidos = ahora;
            limite = Instant::now() + ESPERA_AVANCE;
        }
        let total = bytes(&aviso.datos["totalBytes"]);
        avance(recibidos, (total > 0).then_some(total));
        match aviso.datos["state"].as_str() {
            Some("completed") => return Ok(()),
            Some("canceled") => {
                return Err(Fallo::Temporal(
                    "Se cortó la descarga. Revisa tu conexión y el espacio en disco".to_owned(),
                ));
            }
            _ => {}
        }
    }
}

fn guardar(bajada: &Path, pedido: &Pedido) -> Result<(), Fallo> {
    if std::fs::metadata(bajada).map_err(|e| de_disco(&e))?.len() == 0 {
        return Err(Fallo::Temporal("El video llegó vacío".to_owned()));
    }
    if let Some(carpeta) = pedido.destino.parent() {
        std::fs::create_dir_all(carpeta).map_err(|e| de_disco(&e))?;
    }
    std::fs::rename(bajada, &pedido.destino).map_err(|e| de_disco(&e))?;
    let _ = marcar_de_internet(&pedido.destino, &pedido.url);
    Ok(())
}
