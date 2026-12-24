//! Edge del sistema manejado por DevTools (CDP), siempre con un perfil propio de la app.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use thiserror::Error;
use tokio::process::{Child, Command};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::time::{Instant, sleep, timeout};
use tokio_tungstenite::tungstenite::Message;
use win32job::{ExtendedLimitInfo, Job};

const ESPERA_ARRANQUE: Duration = Duration::from_secs(20);
const ESPERA_RELANZADO: Duration = Duration::from_secs(8);
const ESPERA_ORDEN: Duration = Duration::from_secs(30);
const ESPERA_CIERRE: Duration = Duration::from_secs(5);
const AVISOS: usize = 1024;

#[derive(Debug, Error)]
pub enum ErrorNavegador {
    #[error("No se encontró Microsoft Edge en este equipo")]
    SinEdge,
    #[error("No se pudo abrir Microsoft Edge: {0}")]
    Arranque(String),
    #[error("Microsoft Edge se cerró")]
    Cerrado,
    #[error("Microsoft Edge no respondió a tiempo")]
    SinRespuesta,
    #[error("Microsoft Edge rechazó una orden: {0}")]
    Orden(String),
}

/// Aviso que manda una pestaña, o el navegador, sin que se le pregunte.
#[derive(Debug, Clone)]
pub struct Evento {
    pub metodo: String,
    pub datos: Value,
}

type Respuesta = Result<Value, ErrorNavegador>;

struct Rutas {
    pendientes: HashMap<u64, oneshot::Sender<Respuesta>>,
    pestanas: HashMap<String, mpsc::UnboundedSender<Evento>>,
    /// Avisos del navegador, como el avance de las descargas.
    globales: broadcast::Sender<Evento>,
}

/// Conexión con el navegador. `rutas` queda en `None` cuando se corta.
struct Conexion {
    salida: mpsc::UnboundedSender<String>,
    rutas: Mutex<Option<Rutas>>,
    siguiente: AtomicU64,
}

impl Conexion {
    fn rutas(&self) -> MutexGuard<'_, Option<Rutas>> {
        self.rutas.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn ordenar(&self, pestana: Option<&str>, metodo: &str, parametros: Value) -> Respuesta {
        let id = self.siguiente.fetch_add(1, Ordering::Relaxed);
        let mut orden = json!({"id": id, "method": metodo, "params": parametros});
        if let Some(pestana) = pestana {
            orden["sessionId"] = pestana.into();
        }
        let (aviso, respuesta) = oneshot::channel();
        self.rutas()
            .as_mut()
            .ok_or(ErrorNavegador::Cerrado)?
            .pendientes
            .insert(id, aviso);
        self.salida
            .send(orden.to_string())
            .map_err(|_| ErrorNavegador::Cerrado)?;
        match timeout(ESPERA_ORDEN, respuesta).await {
            Ok(resultado) => resultado.unwrap_or(Err(ErrorNavegador::Cerrado)),
            Err(_) => {
                if let Some(rutas) = self.rutas().as_mut() {
                    rutas.pendientes.remove(&id);
                }
                Err(ErrorNavegador::SinRespuesta)
            }
        }
    }

    fn repartir(&self, mut mensaje: Value) {
        let mut guardia = self.rutas();
        let Some(rutas) = guardia.as_mut() else {
            return;
        };
        if let Some(id) = mensaje.get("id").and_then(Value::as_u64) {
            if let Some(aviso) = rutas.pendientes.remove(&id) {
                let respuesta = match mensaje.get("error") {
                    Some(error) => Err(ErrorNavegador::Orden(
                        error["message"].as_str().unwrap_or_default().to_owned(),
                    )),
                    None => Ok(mensaje["result"].take()),
                };
                // Si quien preguntó ya no espera, la respuesta sobra.
                let _ = aviso.send(respuesta);
            }
            return;
        }
        let metodo = mensaje["method"].as_str().unwrap_or_default().to_owned();
        if metodo == "Target.detachedFromTarget" {
            // Al soltar el canal, la pestaña se entera de que la cerraron.
            if let Some(cerrada) = mensaje["params"]["sessionId"].as_str() {
                rutas.pestanas.remove(cerrada);
            }
            return;
        }
        let evento = Evento {
            metodo,
            datos: mensaje["params"].take(),
        };
        // Que nadie escuche no es un error.
        match mensaje["sessionId"].as_str() {
            Some(pestana) => {
                if let Some(destino) = rutas.pestanas.get(pestana) {
                    let _ = destino.send(evento);
                }
            }
            None => {
                let _ = rutas.globales.send(evento);
            }
        }
    }
}

async fn conectar(direccion: &str) -> Result<Arc<Conexion>, ErrorNavegador> {
    let (canal, _) = tokio_tungstenite::connect_async(direccion)
        .await
        .map_err(|e| ErrorNavegador::Arranque(e.to_string()))?;
    let (mut escritura, mut lectura) = canal.split();
    let (salida, mut ordenes) = mpsc::unbounded_channel::<String>();
    let conexion = Arc::new(Conexion {
        salida,
        rutas: Mutex::new(Some(Rutas {
            pendientes: HashMap::new(),
            pestanas: HashMap::new(),
            globales: broadcast::channel(AVISOS).0,
        })),
        siguiente: AtomicU64::new(1),
    });
    tokio::spawn(async move {
        while let Some(orden) = ordenes.recv().await {
            if escritura.send(Message::text(orden)).await.is_err() {
                break;
            }
        }
    });
    let lector = Arc::clone(&conexion);
    tokio::spawn(async move {
        while let Some(Ok(mensaje)) = lectura.next().await {
            if let Message::Text(texto) = mensaje
                && let Ok(valor) = serde_json::from_str(&texto)
            {
                lector.repartir(valor);
            }
        }
        *lector.rutas() = None;
    });
    Ok(conexion)
}

fn ruta_edge() -> Option<PathBuf> {
    ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|base| PathBuf::from(base).join(r"Microsoft\Edge\Application\msedge.exe"))
        .find(|ruta| ruta.is_file())
}

/// Ata Edge a la app: Windows lo termina cuando se suelta el grupo, aunque la app se caiga.
fn atar(proceso: &Child) -> Result<Job, ErrorNavegador> {
    let fallo = |e: String| ErrorNavegador::Arranque(e);
    let mut limites = ExtendedLimitInfo::new();
    limites.limit_kill_on_job_close();
    let grupo = Job::create_with_limit_info(&limites).map_err(|e| fallo(e.to_string()))?;
    if let Some(manija) = proceso.raw_handle() {
        grupo
            .assign_process(manija as isize)
            .map_err(|e| fallo(e.to_string()))?;
    }
    Ok(grupo)
}

/// Un Edge abierto por la app. Si se descarta sin `cerrar`, termina igual.
pub struct Navegador {
    proceso: Child,
    conexion: Arc<Conexion>,
    agente: String,
    visible: bool,
    /// Edge lo mantiene mientras usa el perfil.
    candado: PathBuf,
    _grupo: Job,
}

impl Navegador {
    /// Abre Edge con el perfil dado, que nunca es el personal del usuario.
    pub async fn abrir(perfil: &Path, visible: bool) -> Result<Self, ErrorNavegador> {
        let edge = ruta_edge().ok_or(ErrorNavegador::SinEdge)?;
        let fallo = |e: std::io::Error| ErrorNavegador::Arranque(e.to_string());
        tokio::fs::create_dir_all(perfil).await.map_err(fallo)?;
        // Edge escribe aquí el puerto que eligió; uno viejo llevaría a otro proceso.
        let archivo_puerto = perfil.join("DevToolsActivePort");
        if let Err(e) = tokio::fs::remove_file(&archivo_puerto).await
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(fallo(e));
        }

        let mut orden = Command::new(edge);
        orden
            .arg(format!("--user-data-dir={}", perfil.display()))
            .args([
                "--remote-debugging-port=0",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-mode",
                "--disable-sync",
                // Sin esto, Edge entra solo con la cuenta de Windows en el perfil nuevo.
                "--disable-features=msImplicitSignin,msEdgeStartupBoost",
                // Evita que Edge se relance en otro proceso, fuera del control de la app.
                "--edge-skip-compat-layer-relaunch",
                "--window-size=1366,768",
            ]);
        if !visible {
            orden.arg("--headless=new");
        }
        let mut proceso = orden
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(fallo)?;

        let grupo = atar(&proceso)?;

        let direccion = esperar_direccion(&mut proceso, &archivo_puerto).await?;
        let conexion = conectar(&direccion).await?;
        let version = conexion
            .ordenar(None, "Browser.getVersion", json!({}))
            .await?;
        // Con «Headless» en el agente, el portal carga pero nunca llama a su API.
        let agente = version["userAgent"]
            .as_str()
            .unwrap_or_default()
            .replace("Headless", "");
        Ok(Self {
            proceso,
            conexion,
            agente,
            visible,
            candado: perfil.join("lockfile"),
            _grupo: grupo,
        })
    }

    /// Toma la pestaña con la que arrancó Edge, o abre una.
    pub async fn pestana(&self) -> Result<Pestana, ErrorNavegador> {
        let destinos = self
            .conexion
            .ordenar(None, "Target.getTargets", json!({}))
            .await?;
        let abierta = destinos["targetInfos"].as_array().and_then(|lista| {
            lista
                .iter()
                .find(|d| d["type"] == "page" && d["url"] == "about:blank")
        });
        match abierta {
            Some(destino) => self.unir(destino["targetId"].clone()).await,
            None => self.pestana_nueva().await,
        }
    }

    pub async fn pestana_nueva(&self) -> Result<Pestana, ErrorNavegador> {
        let mut creada = self
            .conexion
            .ordenar(None, "Target.createTarget", json!({"url": "about:blank"}))
            .await?;
        self.unir(creada["targetId"].take()).await
    }

    /// Guarda las descargas en `carpeta`, con un identificador como nombre, y avisa su avance.
    pub async fn recibir_descargas(&self, carpeta: &Path) -> Result<(), ErrorNavegador> {
        self.conexion
            .ordenar(
                None,
                "Browser.setDownloadBehavior",
                json!({"behavior": "allowAndName", "downloadPath": carpeta, "eventsEnabled": true}),
            )
            .await
            .map(drop)
    }

    /// Avisos del navegador desde este momento.
    pub fn avisos(&self) -> Result<broadcast::Receiver<Evento>, ErrorNavegador> {
        let rutas = self.conexion.rutas();
        let rutas = rutas.as_ref().ok_or(ErrorNavegador::Cerrado)?;
        Ok(rutas.globales.subscribe())
    }

    async fn unir(&self, destino: Value) -> Result<Pestana, ErrorNavegador> {
        let union = self
            .conexion
            .ordenar(
                None,
                "Target.attachToTarget",
                json!({"targetId": destino, "flatten": true}),
            )
            .await?;
        let id = union["sessionId"].as_str().unwrap_or_default().to_owned();
        let (aviso, eventos) = mpsc::unbounded_channel();
        self.conexion
            .rutas()
            .as_mut()
            .ok_or(ErrorNavegador::Cerrado)?
            .pestanas
            .insert(id.clone(), aviso);
        let pestana = Pestana {
            conexion: Arc::clone(&self.conexion),
            id,
            eventos,
        };
        if !self.visible {
            pestana
                .ordenar(
                    "Emulation.setUserAgentOverride",
                    json!({"userAgent": self.agente}),
                )
                .await?;
        }
        Ok(pestana)
    }

    /// Cierra Edge con calma para que guarde las cookies; después termina el proceso.
    pub async fn cerrar(mut self) {
        let _ = self
            .conexion
            .ordenar(None, "Browser.close", json!({}))
            .await;
        // El perfil ya está guardado cuando Edge suelta la conexión y el candado, pero su
        // proceso puede seguir vivo más de un minuto: no se lo espera.
        let cierre = async {
            while self.conexion.rutas().is_some() || self.candado.exists() {
                sleep(Duration::from_millis(50)).await;
            }
        };
        let _ = timeout(ESPERA_CIERRE, cierre).await;
        let _ = self.proceso.kill().await;
    }
}

async fn esperar_direccion(proceso: &mut Child, archivo: &Path) -> Result<String, ErrorNavegador> {
    let mut limite = Instant::now() + ESPERA_ARRANQUE;
    let mut termino = false;
    while Instant::now() < limite {
        if let Ok(texto) = tokio::fs::read_to_string(archivo).await
            && let Some((puerto, ruta)) = texto.trim_end().split_once('\n')
        {
            return Ok(format!("ws://127.0.0.1:{}{}", puerto.trim(), ruta.trim()));
        }
        // Si terminó, o se relanzó en otro proceso, o le pasó el pedido a un Edge ya abierto.
        if !termino && matches!(proceso.try_wait(), Ok(Some(_))) {
            termino = true;
            limite = limite.min(Instant::now() + ESPERA_RELANZADO);
        }
        sleep(Duration::from_millis(100)).await;
    }
    Err(if termino {
        ErrorNavegador::Arranque("ya hay otra ventana de la app usando esta sesión".to_owned())
    } else {
        ErrorNavegador::SinRespuesta
    })
}

pub struct Pestana {
    conexion: Arc<Conexion>,
    id: String,
    eventos: mpsc::UnboundedReceiver<Evento>,
}

impl Pestana {
    pub async fn ordenar(&self, metodo: &str, parametros: Value) -> Respuesta {
        self.conexion
            .ordenar(Some(&self.id), metodo, parametros)
            .await
    }

    /// Siguiente evento, o `Cerrado` si cerraron la pestaña o el navegador.
    pub async fn evento(&mut self) -> Result<Evento, ErrorNavegador> {
        self.eventos.recv().await.ok_or(ErrorNavegador::Cerrado)
    }

    pub async fn cerrar(self) {
        // Si ya estaba cerrada, da igual.
        let _ = self.ordenar("Page.close", json!({})).await;
    }

    pub async fn ir(&self, direccion: &str) -> Result<(), ErrorNavegador> {
        self.ordenar("Page.navigate", json!({"url": direccion}))
            .await
            .map(drop)
    }

    /// Como `evaluar`, pero da `Null` si la página estaba navegando y no pudo responder.
    pub async fn mirar(&self, expresion: &str) -> Respuesta {
        match self.evaluar(expresion).await {
            Err(ErrorNavegador::Orden(_)) => Ok(Value::Null),
            otro => otro,
        }
    }

    /// Valor de una expresión de JavaScript en la página.
    pub async fn evaluar(&self, expresion: &str) -> Respuesta {
        let mut respuesta = self
            .ordenar(
                "Runtime.evaluate",
                json!({"expression": expresion, "returnByValue": true}),
            )
            .await?;
        Ok(respuesta["result"]["value"].take())
    }
}
