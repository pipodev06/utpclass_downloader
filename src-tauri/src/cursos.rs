//! Órdenes de las secciones Cursos, Tareas y Descargas.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::Local;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

use crate::descargas::{Pedido, Tipo, Trabajo};
use crate::nucleo::contenido::Curso;
use crate::nucleo::disco::{carpeta_curso, descargado, estado_en_disco, ruta_archivo};
use crate::nucleo::listado::{Entrada, Listado};
use crate::nucleo::nombres::url_permitida;
use crate::nucleo::periodo::etiqueta_periodo;
use crate::nucleo::tareas::{EstadoTarea, Tarea, fecha_portal};
use crate::nucleo::youtube::pagina_youtube;
use crate::ordenes::{Aplicacion, Resultado, avisar_ventana};
use crate::portal::{Avance, listar};
use crate::sesion::Portal;

/// Grabaciones a medio bajar, dentro de la carpeta de descargas para no copiar entre discos.
const CARPETA_TEMPORAL: &str = ".utpclass-parciales";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VistaCurso {
    id: String,
    nombre: String,
    periodo: String,
    materiales: usize,
    materiales_listos: usize,
    grabaciones: usize,
    grabaciones_listas: usize,
    grabaciones_no_disponibles: usize,
    youtube: usize,
    error: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VistaTarea {
    id: String,
    curso: String,
    tipo: String,
    titulo: String,
    estado: EstadoTarea,
    calificada: bool,
    /// `2026-12-24T23:59`, en hora de Lima.
    vence: Option<String>,
    urgente: bool,
    pasada: bool,
    nueva: bool,
}

#[derive(Serialize)]
pub struct VistaListado {
    fecha: String,
    cursos: Vec<VistaCurso>,
    tareas: Vec<VistaTarea>,
}

/// Avance de la lectura del portal.
#[derive(Clone, Serialize)]
#[serde(tag = "paso", rename_all = "camelCase")]
enum Lectura {
    /// Cursos encontrados: identificador, nombre y periodo.
    Cursos {
        cursos: Vec<(String, String, String)>,
    },
    Curso {
        curso: VistaCurso,
    },
}

fn id_de(curso: &str, seccion: &str) -> String {
    format!("{curso}/{seccion}")
}

fn vista_curso(base: &Path, entrada: &Entrada) -> VistaCurso {
    let disco = estado_en_disco(base, entrada);
    VistaCurso {
        id: id_de(&entrada.course_id, &entrada.section_id),
        nombre: entrada.nombre.clone(),
        periodo: entrada.periodo.clone(),
        materiales: entrada.materiales.len(),
        materiales_listos: disco.materiales,
        grabaciones: entrada.videos.len(),
        grabaciones_listas: disco.videos,
        grabaciones_no_disponibles: disco.videos_no_disponibles,
        youtube: entrada.youtube.len(),
        error: entrada.error,
    }
}

fn vista(base: &Path, listado: &Listado) -> VistaListado {
    let ahora = Local::now().naive_local();
    let tarea = |t: &Tarea| VistaTarea {
        id: t.id.clone(),
        curso: t.curso.clone(),
        tipo: t.tipo.clone(),
        titulo: t.titulo.clone(),
        estado: t.estado,
        calificada: t.calificada,
        vence: fecha_portal(&t.vence).map(|f| f.format("%Y-%m-%dT%H:%M").to_string()),
        urgente: t.es_urgente(ahora),
        pasada: t.es_pasada(ahora),
        nueva: t.es_nueva(ahora),
    };
    VistaListado {
        fecha: listado.fecha.clone(),
        cursos: listado
            .cursos
            .iter()
            .map(|c| vista_curso(base, c))
            .collect(),
        tareas: listado
            .cursos
            .iter()
            .flat_map(|c| &c.tareas)
            .map(tarea)
            .collect(),
    }
}

/// Revisar miles de archivos puede tardar en un disco lento: va fuera del hilo de la interfaz.
async fn aparte<T: Send + 'static>(tarea: impl FnOnce() -> T + Send + 'static) -> Resultado<T> {
    tauri::async_runtime::spawn_blocking(tarea)
        .await
        .map_err(|_| "Algo falló. Vuelve a intentarlo".to_owned())
}

/// Último listado leído, con lo que ya está descargado. `None` si nunca se leyó.
#[tauri::command]
pub async fn ver_cursos(aplicacion: State<'_, Aplicacion>) -> Resultado<Option<VistaListado>> {
    let (listado, base) = (aplicacion.listado(), aplicacion.ajustes().carpeta);
    aparte(move || listado.map(|l| vista(&base, &l))).await
}

/// Lee todos los cursos del portal. Avisa el avance con el evento `lectura`.
#[tauri::command]
pub async fn leer_cursos(
    app: AppHandle,
    aplicacion: State<'_, Aplicacion>,
) -> Resultado<VistaListado> {
    let _turno = aplicacion
        .leyendo
        .try_lock()
        .map_err(|_| "Ya se están leyendo los cursos".to_owned())?;
    let base = aplicacion.ajustes().carpeta;
    let anterior = aplicacion.listado_anterior();
    let emitir = |lectura: Lectura| {
        // Si la ventana ya se cerró, no hay a quién avisar.
        let _ = app.emit("lectura", lectura);
    };
    let listado = listar(
        &aplicacion.almacen,
        &Portal::utp(),
        aplicacion.credenciales().as_ref(),
        anterior.as_deref(),
        |avance| match avance {
            Avance::VentanaAbierta => avisar_ventana(&app),
            Avance::Cursos(cursos) => {
                let fila = |c: &Curso| {
                    (
                        id_de(&c.course_id, &c.section_id),
                        c.nombre.clone(),
                        etiqueta_periodo(&c.periodo),
                    )
                };
                emitir(Lectura::Cursos {
                    cursos: cursos.iter().map(fila).collect(),
                });
            }
            Avance::Curso(entrada) => emitir(Lectura::Curso {
                curso: vista_curso(&base, entrada),
            }),
        },
    )
    .await
    .map_err(|e| e.to_string())?;
    let listado = Arc::new(listado);
    aplicacion.cambiar_listado(Arc::clone(&listado))?;
    aparte(move || vista(&base, &listado)).await
}

fn nombre_de(destino: &Path) -> String {
    destino
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn pedidos(base: &Path, entrada: &Entrada, tipo: Tipo) -> Vec<Pedido> {
    let carpeta = carpeta_curso(base, entrada);
    let pedido = |relativa: &str, url: &str| {
        let destino = ruta_archivo(&carpeta, relativa).ok()?;
        let falta = !descargado(&destino)
            && !(tipo == Tipo::Grabacion && destino.with_extension("skip").exists());
        falta.then(|| Pedido {
            tipo,
            curso: entrada.nombre.clone(),
            nombre: nombre_de(&destino),
            destino,
            url: url.to_owned(),
            temporal: base.join(CARPETA_TEMPORAL),
        })
    };
    match tipo {
        Tipo::Material => entrada
            .materiales
            .iter()
            .filter_map(|m| pedido(&m.archivo, &m.url))
            .collect(),
        Tipo::Grabacion => entrada
            .videos
            .iter()
            .filter_map(|v| pedido(&format!("{}.mp4", v.archivo), &v.url))
            .collect(),
    }
}

/// Deja `youtube.html` en la carpeta del curso: esos videos no se bajan, solo se enlazan.
fn escribir_youtube(base: &Path, entrada: &Entrada) -> std::io::Result<()> {
    if entrada.youtube.is_empty() {
        return Ok(());
    }
    let carpeta = carpeta_curso(base, entrada);
    std::fs::create_dir_all(&carpeta)?;
    std::fs::write(
        carpeta.join("youtube.html"),
        pagina_youtube(&entrada.nombre, &entrada.youtube),
    )
}

/// Pone en la cola lo que falta de esos cursos. Devuelve cuántos archivos agregó.
#[tauri::command]
pub async fn descargar(
    aplicacion: State<'_, Aplicacion>,
    cursos: Vec<String>,
    tipo: Tipo,
) -> Resultado<usize> {
    let listado = aplicacion.listado().ok_or("Primero lee tus cursos")?;
    let ajustes = aplicacion.ajustes();
    let base = ajustes.carpeta;
    let faltan = aparte(move || -> std::io::Result<Vec<Pedido>> {
        std::fs::create_dir_all(&base)?;
        let mut faltan = Vec::new();
        for entrada in &listado.cursos {
            if cursos.contains(&id_de(&entrada.course_id, &entrada.section_id)) {
                if tipo == Tipo::Material {
                    escribir_youtube(&base, entrada)?;
                }
                faltan.extend(pedidos(&base, entrada, tipo));
            }
        }
        Ok(faltan)
    })
    .await?
    .map_err(|e| format!("No se pudo escribir en la carpeta de descargas: {e}"))?;
    Ok(aplicacion
        .descargas
        .agregar(faltan, ajustes.paralelo, aplicacion.credenciales()))
}

#[tauri::command]
pub fn ver_descargas(aplicacion: State<'_, Aplicacion>) -> Vec<Trabajo> {
    aplicacion.descargas.trabajos()
}

#[tauri::command]
pub fn detener_descargas(aplicacion: State<'_, Aplicacion>) {
    aplicacion.descargas.detener();
}

/// Sin `id`, reintenta todo lo que falló o se detuvo.
#[tauri::command]
pub async fn reintentar_descargas(
    aplicacion: State<'_, Aplicacion>,
    id: Option<u64>,
) -> Resultado<()> {
    let paralelo = aplicacion.ajustes().paralelo;
    aplicacion
        .descargas
        .reintentar(id, paralelo, aplicacion.credenciales());
    Ok(())
}

#[tauri::command]
pub fn limpiar_descargas(aplicacion: State<'_, Aplicacion>) -> Vec<Trabajo> {
    aplicacion.descargas.limpiar()
}

#[tauri::command]
pub async fn abrir_carpeta(app: AppHandle, aplicacion: State<'_, Aplicacion>) -> Resultado<()> {
    let carpeta: PathBuf = aplicacion.ajustes().carpeta;
    std::fs::create_dir_all(&carpeta)
        .map_err(|e| format!("No se pudo abrir la carpeta de descargas: {e}"))?;
    app.opener()
        .open_path(carpeta.to_string_lossy(), None::<&str>)
        .map_err(|_| "Windows no pudo abrir la carpeta".to_owned())
}

/// Abre una tarea en el navegador. La dirección sale del listado, no de la interfaz.
#[tauri::command]
pub async fn abrir_tarea(
    app: AppHandle,
    aplicacion: State<'_, Aplicacion>,
    id: String,
) -> Resultado<()> {
    let url = aplicacion
        .listado()
        .and_then(|l| {
            let mut tareas = l.cursos.iter().flat_map(|c| &c.tareas);
            tareas.find(|t| t.id == id).map(|t| t.url.clone())
        })
        .filter(|url| url_permitida(url, &["class.utp.edu.pe"]))
        .ok_or("No se encontró la tarea. Actualiza los cursos")?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|_| "Windows no pudo abrir el navegador".to_owned())
}
