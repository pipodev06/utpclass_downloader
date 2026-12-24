//! Sesión del portal: token guardado e inicio de sesión con Edge.
//! La contraseña la escribe la persona en la ventana de Edge; la app nunca la ve.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;
use tokio::time::{Instant, sleep_until, timeout_at};
use url::{Origin, Url};

use crate::navegador::{ErrorNavegador, Navegador, Pestana};

/// Un token al que le queda menos que esto se da por vencido.
const MARGEN: i64 = 600;
const ESPERA_OCULTO: Duration = Duration::from_secs(40);
const ESPERA_VISIBLE: Duration = Duration::from_secs(5 * 60);
const RECARGA: Duration = Duration::from_secs(15);
const REVISION: Duration = Duration::from_millis(500);

#[derive(Debug, Error)]
pub enum ErrorSesion {
    #[error(transparent)]
    Navegador(#[from] ErrorNavegador),
    #[error("Se cerró la ventana antes de terminar de iniciar sesión")]
    VentanaCerrada,
    #[error("No se completó el inicio de sesión a tiempo. Vuelve a intentarlo")]
    Tiempo,
    #[error("El portal entregó una sesión que la app no reconoce")]
    TokenInvalido,
    #[error("No se pudo guardar la sesión: {0}")]
    Disco(#[from] io::Error),
}

/// Direcciones del portal. Se comparan por origen exacto (esquema, host y puerto).
#[derive(Debug, Clone)]
pub struct Portal {
    pub inicio: Url,
    pub api: Url,
    pub login: Vec<Url>,
}

impl Portal {
    pub fn utp() -> Self {
        let url = |texto| Url::parse(texto).expect("dirección fija y válida");
        Self {
            inicio: url("https://class.utp.edu.pe/student/courses"),
            api: url("https://api-pao.utpxpedition.com"),
            login: vec![
                url("https://auth.utp.edu.pe"),
                url("https://sso.utp.edu.pe"),
            ],
        }
    }

    fn es_api(&self, direccion: &str) -> bool {
        origen(direccion).is_some_and(|o| o == self.api.origin())
    }

    fn es_login(&self, direccion: &str) -> bool {
        origen(direccion).is_some_and(|o| self.login.iter().any(|l| l.origin() == o))
    }
}

fn origen(direccion: &str) -> Option<Origin> {
    Url::parse(direccion).ok().map(|u| u.origin())
}

/// Sesión lista para usar con la API. Sin `Debug` a propósito: lleva el token.
#[derive(Clone, Serialize, Deserialize)]
pub struct Sesion {
    /// Las cabeceras que manda el propio portal; la API espera las mismas.
    pub(crate) headers: BTreeMap<String, String>,
    pub(crate) student_id: String,
    exp: i64,
}

#[derive(Deserialize)]
struct Contenido {
    sub: String,
    exp: i64,
}

impl Sesion {
    /// Arma la sesión con las cabeceras de una petición. `None` si no traen token.
    fn de_cabeceras(cabeceras: &Value) -> Option<Result<Self, ErrorSesion>> {
        let headers: BTreeMap<String, String> = cabeceras
            .as_object()?
            .iter()
            .filter_map(|(nombre, valor)| Some((nombre.to_lowercase(), valor.as_str()?.to_owned())))
            .collect();
        let token = headers.get("authorization")?.strip_prefix("Bearer ")?;
        let contenido = token
            .split('.')
            .nth(1)
            .and_then(|parte| URL_SAFE_NO_PAD.decode(parte.trim_end_matches('=')).ok())
            .and_then(|bytes| serde_json::from_slice::<Contenido>(&bytes).ok())
            .filter(|c| !c.sub.is_empty());
        Some(match contenido {
            Some(Contenido { sub, exp }) => Ok(Self {
                headers,
                student_id: sub,
                exp,
            }),
            None => Err(ErrorSesion::TokenInvalido),
        })
    }

    pub fn vence(&self) -> i64 {
        self.exp
    }

    fn vigente(&self, ahora: i64) -> bool {
        self.exp - ahora > MARGEN
    }
}

/// Carpeta `sesion/`: el token y el perfil de Edge de la app.
#[derive(Debug, Clone)]
pub struct Almacen {
    carpeta: PathBuf,
}

impl Almacen {
    pub fn nuevo(datos: &Path) -> Self {
        Self {
            carpeta: datos.join("sesion"),
        }
    }

    fn ruta_token(&self) -> PathBuf {
        self.carpeta.join("token.json")
    }

    fn perfil(&self) -> PathBuf {
        self.carpeta.join("navegador")
    }

    /// Sesión guardada, si todavía sirve.
    pub fn guardada(&self) -> Option<Sesion> {
        let datos = std::fs::read(self.ruta_token()).ok()?;
        serde_json::from_slice::<Sesion>(&datos)
            .ok()
            .filter(|s| s.vigente(Utc::now().timestamp()))
    }

    fn guardar(&self, sesion: &Sesion) -> io::Result<()> {
        std::fs::create_dir_all(&self.carpeta)?;
        let temporal = self.carpeta.join("token.tmp");
        std::fs::write(&temporal, serde_json::to_vec(sesion)?)?;
        std::fs::rename(temporal, self.ruta_token())
    }

    /// Olvida el token, pero no las cookies: el siguiente inicio puede ser sin contraseña.
    pub fn invalidar(&self) -> io::Result<()> {
        ignorar_ausente(std::fs::remove_file(self.ruta_token()))
    }

    /// Cierra la sesión del todo, para entrar con otra cuenta.
    pub fn cerrar(&self) -> io::Result<()> {
        ignorar_ausente(std::fs::remove_dir_all(&self.carpeta))
    }

    /// Devuelve la sesión guardada o inicia una: primero oculto con las cookies que haya
    /// y, si el portal pide la contraseña, con la ventana visible.
    pub async fn obtener(
        &self,
        portal: &Portal,
        avisar_ventana: impl FnOnce(),
    ) -> Result<Sesion, ErrorSesion> {
        if let Some(sesion) = self.guardada() {
            return Ok(sesion);
        }
        let sesion = match self.capturar(portal, false).await? {
            Some(sesion) => sesion,
            None => {
                avisar_ventana();
                self.capturar(portal, true)
                    .await?
                    .ok_or(ErrorSesion::Tiempo)?
            }
        };
        self.guardar(&sesion)?;
        Ok(sesion)
    }

    async fn capturar(
        &self,
        portal: &Portal,
        visible: bool,
    ) -> Result<Option<Sesion>, ErrorSesion> {
        let navegador = Navegador::abrir(&self.perfil(), visible).await?;
        let resultado = match navegador.pestana().await {
            Ok(mut pestana) => esperar_token(&mut pestana, portal, visible).await,
            Err(error) => Err(error.into()),
        };
        navegador.cerrar().await;
        match resultado {
            Err(ErrorSesion::Navegador(ErrorNavegador::Cerrado)) if visible => {
                Err(ErrorSesion::VentanaCerrada)
            }
            otro => otro,
        }
    }
}

fn ignorar_ausente(resultado: io::Result<()>) -> io::Result<()> {
    match resultado {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        otro => otro,
    }
}

/// Abre el portal y espera su primera llamada a la API con token.
/// `None` si se acabó el tiempo o, en modo oculto, si el portal pide la contraseña.
async fn esperar_token(
    pestana: &mut Pestana,
    portal: &Portal,
    visible: bool,
) -> Result<Option<Sesion>, ErrorSesion> {
    pestana.ordenar("Network.enable", json!({})).await?;
    pestana
        .ordenar("Page.navigate", json!({"url": portal.inicio.as_str()}))
        .await?;
    let inicio = Instant::now();
    let limite = inicio
        + if visible {
            ESPERA_VISIBLE
        } else {
            ESPERA_OCULTO
        };
    let mut recargar = !visible;
    let mut revision = inicio + REVISION;
    while Instant::now() < limite {
        while let Ok(evento) = timeout_at(revision, pestana.evento()).await {
            let evento = evento?;
            let peticion = &evento.datos["request"];
            if evento.metodo == "Network.requestWillBeSent"
                && portal.es_api(peticion["url"].as_str().unwrap_or_default())
                && let Some(sesion) = Sesion::de_cabeceras(&peticion["headers"])
            {
                return sesion.map(Some);
            }
        }
        sleep_until(revision).await;
        revision = Instant::now() + REVISION;
        if visible {
            continue;
        }
        // Al navegar, la página puede no responder un momento: se vuelve a mirar luego.
        let pagina = match pestana
            .evaluar("[location.href, !!document.querySelector('input[type=password]')]")
            .await
        {
            Err(ErrorNavegador::Orden(_)) => continue,
            otro => otro?,
        };
        let en_login = portal.es_login(pagina[0].as_str().unwrap_or_default());
        if en_login && pagina[1] == true {
            return Ok(None);
        }
        if recargar && !en_login && inicio.elapsed() > RECARGA {
            recargar = false;
            pestana.ordenar("Page.reload", json!({})).await?;
        }
    }
    Ok(None)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn cabeceras(contenido: &Value) -> Value {
        let parte = URL_SAFE_NO_PAD.encode(contenido.to_string());
        json!({"Authorization": format!("Bearer x.{parte}.y"), "Accept": "application/json"})
    }

    #[test]
    fn lee_el_token_de_las_cabeceras() {
        let sesion = Sesion::de_cabeceras(&cabeceras(&json!({"sub": "ñ-1", "exp": 10_000})))
            .and_then(Result::ok)
            .expect("token válido");
        assert_eq!(sesion.student_id, "ñ-1");
        assert_eq!(sesion.headers["accept"], "application/json");
        assert!(sesion.vigente(9_399));
        assert!(!sesion.vigente(9_400));
    }

    #[test]
    fn rechaza_tokens_raros() {
        assert!(Sesion::de_cabeceras(&json!({"Accept": "*/*"})).is_none());
        assert!(Sesion::de_cabeceras(&json!({"authorization": "Basic x"})).is_none());
        for malo in [json!({"sub": "", "exp": 1}), json!({"exp": 1}), json!(3)] {
            assert!(matches!(
                Sesion::de_cabeceras(&cabeceras(&malo)),
                Some(Err(ErrorSesion::TokenInvalido))
            ));
        }
    }

    #[test]
    fn compara_el_origen_exacto() {
        let portal = Portal::utp();
        assert!(portal.es_login("https://sso.utp.edu.pe/auth?x=1"));
        assert!(portal.es_api("https://api-pao.utpxpedition.com/learning"));
        for ajena in [
            "http://sso.utp.edu.pe/",
            "https://sso.utp.edu.pe.ejemplo.com/",
            "https://ejemplo.com/?u=https://api-pao.utpxpedition.com",
            "https://sso.utp.edu.pe@ejemplo.com/",
            "",
        ] {
            assert!(!portal.es_login(ajena) && !portal.es_api(ajena), "{ajena}");
        }
    }
}
