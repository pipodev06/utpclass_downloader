//! Sesión del portal: token guardado e inicio de sesión con Edge.
//! La contraseña solo se escribe en los sitios de login de la UTP y de Microsoft.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;
use tokio::sync::{Mutex, OwnedMutexGuard};
use tokio::time::{Instant, sleep, sleep_until, timeout_at};
use url::{Origin, Url};

use crate::navegador::{ErrorNavegador, Navegador, Pestana};

/// Un token al que le queda menos que esto se da por vencido.
const MARGEN: i64 = 600;
const ESPERA_OCULTO: Duration = Duration::from_secs(40);
const ESPERA_VISIBLE: Duration = Duration::from_secs(5 * 60);
const RECARGA: Duration = Duration::from_secs(15);
const REVISION: Duration = Duration::from_millis(500);
const ESPERA_ZOOM: Duration = Duration::from_secs(40);
/// Revisiones seguidas sin moverse para dar una página de Zoom por abierta (3 s).
const REVISIONES_QUIETA: u32 = 6;

#[derive(Debug, Error)]
pub enum ErrorSesion {
    #[error(transparent)]
    Navegador(#[from] ErrorNavegador),
    #[error("Se cerró la ventana antes de terminar de iniciar sesión")]
    VentanaCerrada,
    #[error("No se completó el inicio de sesión a tiempo. Vuelve a intentarlo")]
    Tiempo,
    #[error("Falta tu usuario o tu contraseña de la UTP")]
    FaltanDatos,
    #[error("{0} no aceptó tu usuario o tu contraseña. Revísalos antes de volver a intentarlo")]
    Rechazada(&'static str),
    #[error("Zoom sigue pidiendo iniciar sesión. Vuelve a intentarlo")]
    ZoomInsiste,
    #[error("Hay otro inicio de sesión o una descarga de Zoom en curso. Espera a que termine")]
    Ocupado,
    #[error("El portal entregó una sesión que la app no reconoce")]
    TokenInvalido,
    #[error("No se pudo guardar la sesión: {0}")]
    Disco(#[from] io::Error),
}

/// Usuario y contraseña de la UTP. Sin `Debug` ni `Serialize` a propósito.
#[derive(Clone)]
pub struct Credenciales {
    usuario: String,
    contrasena: String,
}

impl Credenciales {
    /// `None` si falta alguno de los dos.
    pub fn nuevas(usuario: &str, contrasena: &str) -> Option<Self> {
        let usuario = usuario.trim();
        (!usuario.is_empty() && !contrasena.is_empty()).then(|| Self {
            usuario: usuario.to_owned(),
            contrasena: contrasena.to_owned(),
        })
    }

    pub fn usuario(&self) -> &str {
        &self.usuario
    }

    pub(crate) fn contrasena(&self) -> &str {
        &self.contrasena
    }

    /// Microsoft pide el correo completo; el portal, solo el usuario.
    fn con_correo(&self) -> Self {
        let mut copia = self.clone();
        if !copia.usuario.contains('@') {
            copia.usuario.push_str("@utp.edu.pe");
        }
        copia
    }
}

/// Direcciones del inicio de sesión de Zoom. `sso` lleva a Microsoft si no hay sesión.
#[derive(Debug, Clone)]
pub struct Zoom {
    pub sso: Url,
    pub microsoft: Url,
}

impl Zoom {
    pub fn utp() -> Self {
        let url = |texto| Url::parse(texto).expect("dirección fija y válida");
        Self {
            sso: url("https://utpvirtual.zoom.us/profile"),
            microsoft: url("https://login.microsoftonline.com"),
        }
    }

    fn es_zoom(&self, direccion: &str) -> bool {
        Url::parse(direccion).is_ok_and(|u| {
            u.origin() == self.sso.origin()
                || u.scheme() == "https" && u.host_str().is_some_and(|h| h.ends_with(".zoom.us"))
        })
    }

    pub(crate) fn pide_login(&self, direccion: &str) -> bool {
        self.es_zoom(direccion)
            && Url::parse(direccion).is_ok_and(|u| {
                // `/saml/` es el paso entre Zoom y Microsoft, de ida y de vuelta.
                ["/signin", "/web/sso/", "/saml/"]
                    .iter()
                    .any(|ruta| u.path().starts_with(ruta))
            })
    }

    pub(crate) fn es_microsoft(&self, direccion: &str) -> bool {
        origen(direccion).is_some_and(|o| o == self.microsoft.origin())
    }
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
    /// El perfil de Edge admite un solo uso a la vez.
    turno: Arc<Mutex<()>>,
}

/// Turno para usar el perfil de Edge; se devuelve al soltarlo.
pub struct Turno(#[allow(dead_code)] OwnedMutexGuard<()>);

impl Almacen {
    pub fn nuevo(datos: &Path) -> Self {
        Self {
            carpeta: datos.join("sesion"),
            turno: Arc::default(),
        }
    }

    fn tomar_turno(&self) -> Result<Turno, ErrorSesion> {
        Arc::clone(&self.turno)
            .try_lock_owned()
            .map(Turno)
            .map_err(|_| ErrorSesion::Ocupado)
    }

    /// Abre Edge oculto con la sesión guardada. El perfil queda ocupado hasta soltar el turno.
    pub async fn abrir_navegador(&self) -> Result<(Navegador, Turno), ErrorSesion> {
        let turno = self.tomar_turno()?;
        Ok((Navegador::abrir(&self.perfil(), false).await?, turno))
    }

    fn ruta_token(&self) -> PathBuf {
        self.carpeta.join("token.json")
    }

    /// Archivo vacío: su fecha dice cuándo se entró a Zoom.
    fn ruta_zoom(&self) -> PathBuf {
        self.carpeta.join("zoom")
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
    pub fn cerrar(&self) -> Result<(), ErrorSesion> {
        let _turno = self.tomar_turno()?;
        Ok(ignorar_ausente(std::fs::remove_dir_all(&self.carpeta))?)
    }

    /// Devuelve la sesión guardada o inicia una con Edge oculto. Solo abre la ventana si el
    /// portal pide algo que la app no sabe completar.
    pub async fn obtener(
        &self,
        portal: &Portal,
        credenciales: Option<&Credenciales>,
        avisar_ventana: impl FnOnce(),
    ) -> Result<Sesion, ErrorSesion> {
        if let Some(sesion) = self.guardada() {
            return Ok(sesion);
        }
        self.renovar(portal, credenciales, avisar_ventana).await
    }

    /// Inicia sesión aunque la guardada todavía sirva; solo la reemplaza si lo logra.
    pub async fn renovar(
        &self,
        portal: &Portal,
        credenciales: Option<&Credenciales>,
        avisar_ventana: impl FnOnce(),
    ) -> Result<Sesion, ErrorSesion> {
        let sesion = match self.entrar(portal, credenciales, false).await {
            Err(ErrorSesion::Tiempo) if credenciales.is_some() => {
                avisar_ventana();
                self.entrar(portal, credenciales, true).await?
            }
            otro => otro?,
        };
        self.guardar(&sesion)?;
        Ok(sesion)
    }

    async fn entrar(
        &self,
        portal: &Portal,
        credenciales: Option<&Credenciales>,
        visible: bool,
    ) -> Result<Sesion, ErrorSesion> {
        self.con_pestana(visible, async |pestana| {
            esperar_token(pestana, portal, credenciales, visible).await
        })
        .await
    }

    /// Inicia sesión en Zoom, si hace falta. `prueba` es una página que exige esa sesión.
    pub async fn entrar_zoom(
        &self,
        zoom: &Zoom,
        prueba: &Url,
        credenciales: Option<&Credenciales>,
        avisar_ventana: impl FnOnce(),
    ) -> Result<(), ErrorSesion> {
        let oculto = self
            .con_pestana(false, async |pestana| {
                asegurar_zoom(pestana, zoom, prueba, credenciales, false).await
            })
            .await;
        let resultado = match oculto {
            Err(ErrorSesion::Tiempo | ErrorSesion::ZoomInsiste) if credenciales.is_some() => {
                avisar_ventana();
                self.con_pestana(true, async |pestana| {
                    asegurar_zoom(pestana, zoom, prueba, credenciales, true).await
                })
                .await
            }
            otro => otro,
        };
        match &resultado {
            Ok(()) => std::fs::write(self.ruta_zoom(), [])?,
            // No se llegó a comprobar la sesión: puede seguir sirviendo.
            Err(ErrorSesion::Ocupado) => {}
            Err(_) => self.olvidar_zoom()?,
        }
        resultado
    }

    /// Zoom pidió iniciar sesión: la fecha guardada ya no vale.
    pub fn olvidar_zoom(&self) -> io::Result<()> {
        ignorar_ausente(std::fs::remove_file(self.ruta_zoom()))
    }

    /// Última vez que se entró a Zoom. Esa sesión puede haber vencido desde entonces.
    pub fn zoom_iniciado(&self) -> Option<SystemTime> {
        std::fs::metadata(self.ruta_zoom()).ok()?.modified().ok()
    }

    async fn con_pestana<T>(
        &self,
        visible: bool,
        tarea: impl AsyncFnOnce(&mut Pestana) -> Result<T, ErrorSesion>,
    ) -> Result<T, ErrorSesion> {
        let _turno = self.tomar_turno()?;
        let navegador = Navegador::abrir(&self.perfil(), visible).await?;
        let resultado = match navegador.pestana().await {
            Ok(mut pestana) => tarea(&mut pestana).await,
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

fn limite(visible: bool) -> Instant {
    Instant::now()
        + if visible {
            ESPERA_VISIBLE
        } else {
            ESPERA_OCULTO
        }
}

/// Funciones para las páginas de login. Escriben como lo haría la persona, para que la página
/// se entere, y comprueban el sitio en el mismo paso: la contraseña no puede ir a otro.
const AYUDAS: &str = r#"
const visible = (s) => [...document.querySelectorAll(s)].find((e) =>
  e.getClientRects().length && e.getAttribute('aria-hidden') !== 'true' && !e.disabled);
const escribir = (campo, valor) => {
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(campo, valor);
  for (const e of ['input', 'change']) campo.dispatchEvent(new Event(e, { bubbles: true }));
};
"#;

/// Rellena y envía el formulario del portal, una sola vez por página.
const LOGIN_PORTAL: &str = r#"
if (!sitios.includes(location.origin)) return 'fuera';
if (window.enviadoPorLaApp) return 'enviado';
const contrasena = visible('input[type=password]');
if (!contrasena) return 'sin formulario';
if (!datos) return 'pide';
const usuario = ['#username', '[name=username]', 'input[type=email]', 'input[type=text]']
  .map(visible).find(Boolean);
const boton = ['input[type=submit]', 'button[type=submit]', 'button#kc-login'].map(visible).find(Boolean);
if (!boton) return 'sin formulario';
if (usuario) escribir(usuario, datos.usuario);
escribir(contrasena, datos.contrasena);
window.enviadoPorLaApp = true;
boton.click();
return 'envia';
"#;

/// Un paso del login de Microsoft, según lo que muestre la página.
const LOGIN_MICROSOFT: &str = r#"
if (!sitios.includes(location.origin)) return 'fuera';
if (visible('#passwordError')) return 'rechaza contrasena';
if (visible('#usernameError')) return 'rechaza correo';
const cuentas = [...document.querySelectorAll('[role=button][data-test-id]')];
const otra = visible('#otherTile');
if (cuentas.length && otra) {
  if (!datos) return 'pide';
  if (window.cuentaElegidaPorLaApp) return 'espera';
  window.cuentaElegidaPorLaApp = true;
  const suya = (c) => c.dataset.testId.toLowerCase() === datos.usuario.toLowerCase();
  (cuentas.find(suya) ?? otra).click();
  return 'elige cuenta';
}
const boton = visible('#idSIButton9');
if (!boton) return 'espera';
if (visible('#KmsiCheckboxField, #idBtn_Back') && !visible('input[name=passwd], input[name=loginfmt]')) {
  boton.click();
  return 'mantiene';
}
const pendiente = [['input[name=passwd]', 'contrasena'], ['input[name=loginfmt]', 'usuario']]
  .map(([s, dato]) => [visible(s), dato]).find(([campo]) => campo);
if (!pendiente) return 'espera';
if (!datos) return 'pide';
const [campo, dato] = pendiente;
window.enviadosPorLaApp ??= {};
if (window.enviadosPorLaApp[dato]) return 'espera';
window.enviadosPorLaApp[dato] = true;
escribir(campo, datos[dato]);
boton.click();
return 'envia ' + dato;
"#;

fn guion(cuerpo: &str, sitios: &[Url], datos: Option<&Credenciales>) -> String {
    let sitios: Vec<String> = sitios
        .iter()
        .map(|s| s.origin().ascii_serialization())
        .collect();
    let datos = datos.map(|c| json!({"usuario": c.usuario, "contrasena": c.contrasena}));
    format!(
        "((sitios, datos) => {{{AYUDAS}{cuerpo}}})({}, {})",
        json!(sitios),
        json!(datos)
    )
}

/// Abre el portal, entra si lo pide y espera su primera llamada a la API con token.
async fn esperar_token(
    pestana: &mut Pestana,
    portal: &Portal,
    credenciales: Option<&Credenciales>,
    visible: bool,
) -> Result<Sesion, ErrorSesion> {
    pestana.ordenar("Network.enable", json!({})).await?;
    pestana.ir(portal.inicio.as_str()).await?;
    let limite = limite(visible);
    let recarga = Instant::now() + RECARGA;
    let mut recargar = !visible;
    let mut enviado = false;
    let mut revision = Instant::now() + REVISION;
    while Instant::now() < limite {
        while let Ok(evento) = timeout_at(revision, pestana.evento()).await {
            let evento = evento?;
            let peticion = &evento.datos["request"];
            if evento.metodo == "Network.requestWillBeSent"
                && portal.es_api(peticion["url"].as_str().unwrap_or_default())
                && let Some(sesion) = Sesion::de_cabeceras(&peticion["headers"])
            {
                return sesion;
            }
        }
        sleep_until(revision).await;
        revision = Instant::now() + REVISION;
        // Los datos se mandan una sola vez: repetir una contraseña mala bloquea la cuenta.
        let datos = credenciales.filter(|_| !enviado);
        let paso = pestana
            .mirar(&guion(LOGIN_PORTAL, &portal.login, datos))
            .await?;
        match paso.as_str() {
            Some("envia") => enviado = true,
            // En la ventana visible, la persona puede corregirlo.
            Some("pide") if !visible => {
                return Err(if enviado {
                    ErrorSesion::Rechazada("El portal")
                } else {
                    ErrorSesion::FaltanDatos
                });
            }
            Some("fuera") if recargar && Instant::now() > recarga => {
                recargar = false;
                pestana.ordenar("Page.reload", json!({})).await?;
            }
            _ => {}
        }
    }
    Err(ErrorSesion::Tiempo)
}

/// Deja iniciada la sesión de Zoom en el perfil, pasando por la cuenta Microsoft de la UTP.
async fn asegurar_zoom(
    pestana: &mut Pestana,
    zoom: &Zoom,
    prueba: &Url,
    credenciales: Option<&Credenciales>,
    visible: bool,
) -> Result<(), ErrorSesion> {
    if abre_en_zoom(pestana, zoom, prueba).await? {
        return Ok(());
    }
    let limite = limite(visible);
    let correo = credenciales.map(Credenciales::con_correo);
    pestana.ir(zoom.sso.as_str()).await?;
    let mut enviado = false;
    let mut quieta = 0;
    while Instant::now() < limite {
        sleep(REVISION).await;
        let direccion = pestana.mirar("location.href").await?;
        let direccion = direccion.as_str().unwrap_or_default();
        if zoom.es_zoom(direccion) {
            if zoom.pide_login(direccion) {
                quieta = 0;
                pestana.mirar(CONTINUAR_ZOOM).await?;
                continue;
            }
            // Irse antes de que termine de volver de Microsoft perdería la sesión.
            quieta += 1;
            if quieta < REVISIONES_QUIETA {
                continue;
            }
            // Volver a la página de prueba confirma que la sesión sirve de verdad.
            return if abre_en_zoom(pestana, zoom, prueba).await? {
                Ok(())
            } else {
                Err(ErrorSesion::ZoomInsiste)
            };
        }
        quieta = 0;
        let sitio = std::slice::from_ref(&zoom.microsoft);
        let datos = correo.as_ref().filter(|_| !enviado);
        let paso = pestana.mirar(&guion(LOGIN_MICROSOFT, sitio, datos)).await?;
        match paso.as_str() {
            Some("envia contrasena") => enviado = true,
            Some("rechaza contrasena" | "rechaza correo") if !visible => {
                return Err(ErrorSesion::Rechazada("Microsoft"));
            }
            Some("pide") if !visible && !enviado => return Err(ErrorSesion::FaltanDatos),
            _ => {}
        }
    }
    Err(ErrorSesion::Tiempo)
}

/// Pulsa el botón de la página de Zoom que lleva a Microsoft, una vez por página.
const CONTINUAR_ZOOM: &str = r#"(() => {
const boton = [...document.querySelectorAll('button, a, input[type=submit]')]
  .find((b) => /^(continue|continuar)$/i.test((b.innerText || b.value || '').trim()));
if (!boton || window.enviadoPorLaApp) return;
window.enviadoPorLaApp = true;
boton.click();
})()"#;

/// Abre una página de Zoom y dice si se quedó ahí, sin que la manden a iniciar sesión.
async fn abre_en_zoom(pestana: &Pestana, zoom: &Zoom, prueba: &Url) -> Result<bool, ErrorSesion> {
    pestana.ir(prueba.as_str()).await?;
    let limite = Instant::now() + ESPERA_ZOOM;
    let mut quieta = 0;
    while Instant::now() < limite {
        sleep(REVISION).await;
        let direccion = pestana
            .mirar("document.readyState === 'loading' ? '' : location.href")
            .await?;
        let direccion = direccion.as_str().unwrap_or_default();
        if zoom.pide_login(direccion) || zoom.es_microsoft(direccion) {
            return Ok(false);
        }
        // Zoom redirige con JavaScript un momento después de cargar.
        quieta = if zoom.es_zoom(direccion) {
            quieta + 1
        } else {
            0
        };
        if quieta == REVISIONES_QUIETA {
            return Ok(true);
        }
    }
    Err(ErrorSesion::Tiempo)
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
    fn agrega_el_correo_solo_si_falta() {
        let correo = |u| Credenciales::nuevas(u, "x").map(|c| c.con_correo().usuario);
        assert_eq!(correo(" u1 ").as_deref(), Some("u1@utp.edu.pe"));
        assert_eq!(correo("u1@otra.pe").as_deref(), Some("u1@otra.pe"));
        assert!(correo("  ").is_none() && Credenciales::nuevas("u1", "").is_none());
    }

    #[test]
    fn reconoce_cuando_zoom_pide_login() {
        let zoom = Zoom::utp();
        assert!(!zoom.pide_login("https://zoom.us.ejemplo.com/signin"));
        assert!(zoom.pide_login("https://us02web.zoom.us/signin?x=1"));
        assert!(zoom.pide_login("https://utpvirtual.zoom.us/web/sso/login"));
        assert!(zoom.pide_login("https://utpvirtual.zoom.us/saml/login?from=x"));
        assert!(!zoom.pide_login("https://utpvirtual.zoom.us/rec/share/abc"));
        assert!(!zoom.es_microsoft("https://login.microsoftonline.com.ejemplo.com/"));
    }

    #[test]
    fn compara_el_origen_exacto() {
        let portal = Portal::utp();
        assert!(portal.es_api("https://api-pao.utpxpedition.com/learning"));
        for ajena in [
            "http://api-pao.utpxpedition.com/",
            "https://api-pao.utpxpedition.com.ejemplo.com/",
            "https://ejemplo.com/?u=https://api-pao.utpxpedition.com",
            "https://api-pao.utpxpedition.com@ejemplo.com/",
            "",
        ] {
            assert!(!portal.es_api(ajena), "{ajena}");
        }
    }
}
