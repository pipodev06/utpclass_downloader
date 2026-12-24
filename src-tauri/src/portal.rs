//! Cliente de la API del portal y armado del listado.

use std::time::Duration;

use chrono::Local;
use futures_util::{StreamExt, stream};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::{Client, StatusCode, redirect};
use serde_json::Value;
use thiserror::Error;
use url::Url;

use crate::nucleo::contenido::{Curso, cursos};
use crate::nucleo::listado::{Entrada, Listado, armar_entrada, entrada_anterior};
use crate::sesion::{Almacen, Credenciales, ErrorSesion, Portal, Sesion};

const ESPERA: Duration = Duration::from_secs(30);
const PARALELO: usize = 8;

#[derive(Debug, Error)]
pub enum ErrorApi {
    #[error("No se pudo conectar con el portal. Revisa tu conexión")]
    Conexion,
    #[error("El portal respondió con un error ({0})")]
    Estado(StatusCode),
    #[error("El portal respondió algo que la app no entiende; puede haber cambiado")]
    Formato,
}

#[derive(Debug, Error)]
pub enum ErrorListado {
    #[error(transparent)]
    Sesion(#[from] ErrorSesion),
    #[error(transparent)]
    Api(#[from] ErrorApi),
    #[error("El portal no devolvió ningún curso. Vuelve a intentarlo")]
    SinCursos,
    #[error("El portal no respondió por ninguno de tus cursos. Vuelve a intentarlo")]
    TodosFallaron,
}

/// Lo que va pasando mientras se arma el listado.
pub enum Avance<'a> {
    /// Se abrió la ventana de Edge: el portal pide algo que la app no sabe completar.
    VentanaAbierta,
    Cursos(&'a [Curso]),
    Curso(&'a Entrada),
}

struct Api {
    cliente: Client,
    base: Url,
    estudiante: String,
}

impl Api {
    fn nueva(sesion: &Sesion, base: &Url) -> Result<Self, ErrorApi> {
        let cabeceras: HeaderMap = sesion
            .headers
            .iter()
            // Estas las pone el cliente según la conexión.
            .filter(|(n, _)| !matches!(n.as_str(), "host" | "content-length" | "accept-encoding"))
            .filter_map(|(nombre, valor)| {
                let mut valor = HeaderValue::from_str(valor).ok()?;
                valor.set_sensitive(true);
                Some((HeaderName::from_bytes(nombre.as_bytes()).ok()?, valor))
            })
            .collect();
        let cliente = Client::builder()
            .default_headers(cabeceras)
            .timeout(ESPERA)
            // Una redirección se llevaría las cabeceras de la sesión a otro sitio.
            .redirect(redirect::Policy::none())
            .build()
            .map_err(|_| ErrorApi::Conexion)?;
        Ok(Self {
            cliente,
            base: base.clone(),
            estudiante: sesion.student_id.clone(),
        })
    }

    async fn pedir(&self, ruta: &[&str], consulta: &[(&str, &str)]) -> Result<Value, ErrorApi> {
        let mut direccion = self.base.clone();
        direccion
            .path_segments_mut()
            .map_err(|()| ErrorApi::Formato)?
            .clear()
            .extend(ruta);
        if !consulta.is_empty() {
            direccion.query_pairs_mut().extend_pairs(consulta);
        }
        let respuesta = self
            .cliente
            .get(direccion)
            .send()
            .await
            .map_err(|_| ErrorApi::Conexion)?;
        if !respuesta.status().is_success() {
            return Err(ErrorApi::Estado(respuesta.status()));
        }
        let cuerpo = respuesta.bytes().await.map_err(|_| ErrorApi::Conexion)?;
        serde_json::from_slice(&cuerpo).map_err(|_| ErrorApi::Formato)
    }

    async fn cursos(&self) -> Result<Vec<Curso>, ErrorApi> {
        let ruta = ["learning", "student", &self.estudiante, "dashboard-courses"];
        Ok(cursos(&self.pedir(&ruta, &[]).await?))
    }

    async fn entrada(&self, curso: &Curso, anterior: Option<&Entrada>) -> Entrada {
        let (c, s) = (curso.course_id.as_str(), curso.section_id.as_str());
        let ruta = ["course", "student", "courses", c, "sections", s, "full"];
        let reunion = ["course", "student", "video-conference", "meeting"];
        let consulta = [("courseId", c), ("sectionId", s)];
        let (contenido, zoom) =
            tokio::join!(self.pedir(&ruta, &[]), self.pedir(&reunion, &consulta));
        armar_entrada(curso, contenido.ok().as_ref(), zoom.ok().as_ref(), anterior)
    }
}

/// Pide los cursos. Si la API rechaza el token o no trae cursos, inicia sesión otra vez.
async fn abrir(
    almacen: &Almacen,
    portal: &Portal,
    credenciales: Option<&Credenciales>,
    avisar: &impl Fn(Avance<'_>),
) -> Result<(Api, Vec<Curso>), ErrorListado> {
    let mut reintento = false;
    loop {
        let sesion = almacen
            .obtener(portal, credenciales, || avisar(Avance::VentanaAbierta))
            .await?;
        let api = Api::nueva(&sesion, &portal.api)?;
        let fallo = match api.cursos().await {
            Ok(cursos) if cursos.is_empty() => ErrorListado::SinCursos,
            Ok(cursos) => return Ok((api, cursos)),
            Err(ErrorApi::Estado(e))
                if matches!(e, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) =>
            {
                ErrorApi::Estado(e).into()
            }
            // Sin red o con el portal caído, el token sigue siendo bueno.
            Err(error) => return Err(error.into()),
        };
        if reintento {
            return Err(fallo);
        }
        reintento = true;
        almacen.invalidar().map_err(ErrorSesion::from)?;
    }
}

/// Consulta todo el portal y arma el listado. No lo guarda en disco.
pub async fn listar(
    almacen: &Almacen,
    portal: &Portal,
    credenciales: Option<&Credenciales>,
    anterior: Option<&Listado>,
    avisar: impl Fn(Avance<'_>),
) -> Result<Listado, ErrorListado> {
    let (api, cursos) = abrir(almacen, portal, credenciales, &avisar).await?;
    avisar(Avance::Cursos(&cursos));
    let anteriores = anterior.map_or(&[][..], |l| &l.cursos);
    let (api, avisar) = (&api, &avisar);
    let lecturas: Vec<_> = cursos
        .iter()
        .map(|curso| async move {
            let entrada = api
                .entrada(curso, entrada_anterior(anteriores, curso))
                .await;
            avisar(Avance::Curso(&entrada));
            entrada
        })
        .collect();
    let entradas: Vec<Entrada> = stream::iter(lecturas).buffered(PARALELO).collect().await;
    if entradas.iter().all(|e| e.error) {
        return Err(ErrorListado::TodosFallaron);
    }
    Ok(Listado::nuevo(
        entradas,
        anterior,
        Local::now().naive_local(),
    ))
}
