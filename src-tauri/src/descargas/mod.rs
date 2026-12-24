//! Cola de descargas: qué falta bajar, qué se está bajando y cómo terminó.

pub mod archivo;
mod zoom;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::{Notify, OnceCell, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep};

use crate::sesion::{Almacen, Credenciales};
use zoom::SesionZoom;

/// Cada cuánto se avisa el avance a la interfaz.
const RITMO: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tipo {
    Material,
    Grabacion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Estado {
    EnCola,
    EnCurso,
    Lista,
    /// Zoom ya la borró: no tiene sentido reintentar.
    NoDisponible,
    Fallida,
    Detenida,
}

/// Lo que hace falta para bajar un archivo.
#[derive(Debug, Clone)]
pub struct Pedido {
    pub tipo: Tipo,
    pub curso: String,
    pub nombre: String,
    pub destino: PathBuf,
    pub url: String,
    /// Dónde quedan las grabaciones a medio bajar; en el mismo disco que el destino.
    pub temporal: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trabajo {
    id: u64,
    tipo: Tipo,
    curso: String,
    nombre: String,
    pub estado: Estado,
    pub mensaje: Option<String>,
    recibidos: u64,
    total: Option<u64>,
    /// Bytes por segundo.
    velocidad: u64,
    #[serde(skip)]
    pedido: Pedido,
}

/// Por qué no se pudo bajar un archivo.
#[derive(Debug)]
pub enum Fallo {
    /// Vale la pena volver a intentarlo solo.
    Temporal(String),
    Definitivo(String),
    NoDisponible,
    PideLogin,
}

#[derive(Default)]
struct Cola {
    trabajos: BTreeMap<u64, Trabajo>,
    siguiente: u64,
    paralelo: usize,
    credenciales: Option<Credenciales>,
    corriendo: HashSet<Tipo>,
    cambios: HashSet<u64>,
}

impl Cola {
    fn en_curso(&self) -> usize {
        self.trabajos
            .values()
            .filter(|t| t.estado == Estado::EnCurso)
            .count()
    }

    fn cambiar(&mut self, id: u64, cambio: impl FnOnce(&mut Trabajo)) {
        if let Some(trabajo) = self.trabajos.get_mut(&id) {
            cambio(trabajo);
            self.cambios.insert(id);
        }
    }

    fn cambiar_todos(&mut self, elegir: impl Fn(&Trabajo) -> bool, cambio: impl Fn(&mut Trabajo)) {
        for (id, trabajo) in &mut self.trabajos {
            if elegir(trabajo) {
                cambio(trabajo);
                self.cambios.insert(*id);
            }
        }
    }
}

fn encolar(trabajo: &mut Trabajo) {
    trabajo.estado = Estado::EnCola;
    trabajo.mensaje = None;
    trabajo.recibidos = 0;
    trabajo.total = None;
}

type Avisar<T> = Box<dyn Fn(T) + Send + Sync>;

pub struct Descargas {
    cola: Mutex<Cola>,
    almacen: Almacen,
    cliente: reqwest::Client,
    /// Sube con cada «Detener»; las descargas en curso se cortan al verlo.
    detener: watch::Sender<u64>,
    /// Se mueve cuando cambia la cola o se libera un cupo.
    movimiento: watch::Sender<u64>,
    avance: Notify,
    avisar: Avisar<Vec<Trabajo>>,
    avisar_ventana: Avisar<()>,
}

impl Descargas {
    pub fn nuevas(
        almacen: Almacen,
        avisar: impl Fn(Vec<Trabajo>) + Send + Sync + 'static,
        avisar_ventana: impl Fn(()) + Send + Sync + 'static,
    ) -> Result<Arc<Self>, reqwest::Error> {
        Ok(Arc::new(Self {
            cola: Mutex::default(),
            almacen,
            cliente: archivo::cliente()?,
            detener: watch::Sender::new(0),
            movimiento: watch::Sender::new(0),
            avance: Notify::new(),
            avisar: Box::new(avisar),
            avisar_ventana: Box::new(avisar_ventana),
        }))
    }

    fn cola(&self) -> MutexGuard<'_, Cola> {
        self.cola.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn mover(&self) {
        self.movimiento.send_modify(|n| *n += 1);
        self.avance.notify_one();
    }

    pub fn trabajos(&self) -> Vec<Trabajo> {
        self.cola().trabajos.values().cloned().collect()
    }

    /// Agrega a la cola lo que no estaba y vuelve a encolar lo que falló. Devuelve cuántos.
    pub fn agregar(
        self: &Arc<Self>,
        pedidos: Vec<Pedido>,
        paralelo: u8,
        credenciales: Option<Credenciales>,
    ) -> usize {
        let mut agregados = 0;
        {
            let mut cola = self.cola();
            cola.paralelo = paralelo.into();
            cola.credenciales = credenciales;
            let conocidos: HashMap<PathBuf, u64> = cola
                .trabajos
                .values()
                .map(|t| (t.pedido.destino.clone(), t.id))
                .collect();
            for pedido in pedidos {
                let id = conocidos.get(&pedido.destino).copied();
                let activo = id
                    .and_then(|id| cola.trabajos.get(&id))
                    .is_some_and(|t| matches!(t.estado, Estado::EnCola | Estado::EnCurso));
                if activo {
                    continue;
                }
                let id = id.unwrap_or_else(|| {
                    cola.siguiente += 1;
                    cola.siguiente
                });
                let trabajo = Trabajo {
                    id,
                    tipo: pedido.tipo,
                    curso: pedido.curso.clone(),
                    nombre: pedido.nombre.clone(),
                    estado: Estado::EnCola,
                    mensaje: None,
                    recibidos: 0,
                    total: None,
                    velocidad: 0,
                    pedido,
                };
                cola.trabajos.insert(id, trabajo);
                cola.cambios.insert(id);
                agregados += 1;
            }
        }
        self.arrancar();
        agregados
    }

    /// Vuelve a encolar un trabajo o, sin `id`, todos los que fallaron o se detuvieron.
    pub fn reintentar(
        self: &Arc<Self>,
        id: Option<u64>,
        paralelo: u8,
        credenciales: Option<Credenciales>,
    ) {
        {
            let mut cola = self.cola();
            cola.paralelo = paralelo.into();
            cola.credenciales = credenciales;
            cola.cambiar_todos(
                |t| {
                    id.is_none_or(|id| t.id == id)
                        && matches!(t.estado, Estado::Fallida | Estado::Detenida)
                },
                encolar,
            );
        }
        self.arrancar();
    }

    pub fn cambiar_paralelo(&self, paralelo: u8) {
        self.cola().paralelo = paralelo.into();
        self.mover();
    }

    pub fn detener(&self) {
        {
            let mut cola = self.cola();
            cola.cambiar_todos(
                |t| t.estado == Estado::EnCola,
                |t| t.estado = Estado::Detenida,
            );
            // Con la cola tomada: ninguna descarga puede empezar entre los dos pasos.
            self.detener.send_modify(|n| *n += 1);
        }
        self.mover();
    }

    /// Quita de la lista lo que ya terminó.
    pub fn limpiar(&self) -> Vec<Trabajo> {
        self.cola()
            .trabajos
            .retain(|_, t| matches!(t.estado, Estado::EnCola | Estado::EnCurso));
        self.trabajos()
    }

    fn arrancar(self: &Arc<Self>) {
        let nuevos: Vec<Tipo> = {
            let mut cola = self.cola();
            [Tipo::Material, Tipo::Grabacion]
                .into_iter()
                .filter(|tipo| {
                    let hay = cola
                        .trabajos
                        .values()
                        .any(|t| t.tipo == *tipo && t.estado == Estado::EnCola);
                    hay && cola.corriendo.insert(*tipo)
                })
                .collect()
        };
        for tipo in nuevos {
            tokio::spawn(Arc::clone(self).correr(tipo));
        }
        self.mover();
    }

    /// Toma el siguiente trabajo si hay cupo.
    fn tomar(&self, tipo: Tipo) -> Option<(u64, Pedido, watch::Receiver<u64>)> {
        let mut cola = self.cola();
        if cola.en_curso() >= cola.paralelo.max(1) {
            return None;
        }
        let id = cola
            .trabajos
            .values()
            .find(|t| t.tipo == tipo && t.estado == Estado::EnCola)?
            .id;
        cola.cambiar(id, |t| t.estado = Estado::EnCurso);
        let pedido = cola.trabajos[&id].pedido.clone();
        Some((id, pedido, self.detener.subscribe()))
    }

    /// Deja de correr si ya no queda nada de este tipo en la cola.
    fn terminar(&self, tipo: Tipo) -> bool {
        let mut cola = self.cola();
        let queda = cola
            .trabajos
            .values()
            .any(|t| t.tipo == tipo && t.estado == Estado::EnCola);
        if !queda {
            cola.corriendo.remove(&tipo);
        }
        !queda
    }

    async fn correr(self: Arc<Self>, tipo: Tipo) {
        let mut movimiento = self.movimiento.subscribe();
        // Se abre con la primera grabación. Si falla, el error vale para todas: así una
        // contraseña mala se envía una sola vez.
        let mut zoom = Arc::new(OnceCell::<Result<SesionZoom, String>>::new());
        let mut tareas = JoinSet::new();
        loop {
            movimiento.borrow_and_update();
            while let Some((id, pedido, detener)) = self.tomar(tipo) {
                let (cola, zoom) = (Arc::clone(&self), Arc::clone(&zoom));
                tareas.spawn(async move { cola.atender(id, &pedido, detener, &zoom).await });
            }
            if tareas.is_empty() {
                // Edge se cierra antes de terminar: el siguiente en abrirlo necesita el perfil.
                if let Some(celda) = Arc::get_mut(&mut zoom)
                    && !self.queda(tipo)
                    && let Some(Ok(sesion)) = celda.take()
                {
                    sesion.cerrar().await;
                }
                if self.terminar(tipo) {
                    break;
                }
            }
            tokio::select! {
                Some(_) = tareas.join_next() => {}
                _ = movimiento.changed() => {}
            }
        }
        self.mover();
    }

    fn queda(&self, tipo: Tipo) -> bool {
        self.cola()
            .trabajos
            .values()
            .any(|t| t.tipo == tipo && t.estado == Estado::EnCola)
    }

    async fn atender(
        &self,
        id: u64,
        pedido: &Pedido,
        mut detener: watch::Receiver<u64>,
        zoom: &OnceCell<Result<SesionZoom, String>>,
    ) {
        let avance = |recibidos, total| {
            self.cola().cambiar(id, |t| {
                t.recibidos = recibidos;
                t.total = total;
            });
            self.avance.notify_one();
        };
        let bajar = async {
            match pedido.tipo {
                Tipo::Material => archivo::bajar(&self.cliente, pedido, &avance).await,
                Tipo::Grabacion => {
                    let sesion = zoom.get_or_init(|| self.abrir_zoom(pedido)).await;
                    match sesion {
                        Ok(sesion) => sesion.bajar(pedido, &avance).await,
                        Err(mensaje) => Err(Fallo::Definitivo(mensaje.clone())),
                    }
                }
            }
        };
        let resultado = tokio::select! {
            resultado = bajar => Some(resultado),
            _ = detener.changed() => None,
        };
        {
            let mut cola = self.cola();
            let (estado, mensaje) = match resultado {
                None => (Estado::Detenida, None),
                Some(Ok(())) => (Estado::Lista, None),
                Some(Err(Fallo::NoDisponible)) => (Estado::NoDisponible, None),
                Some(Err(Fallo::Temporal(m) | Fallo::Definitivo(m))) => (Estado::Fallida, Some(m)),
                Some(Err(Fallo::PideLogin)) => {
                    let mensaje = "Zoom pide iniciar sesión para esta grabación".to_owned();
                    let insiste = zoom
                        .get()
                        .and_then(|z| z.as_ref().ok())
                        .is_some_and(SesionZoom::insiste);
                    if insiste {
                        // Se venció a mitad de camino: seguir solo daría más fallos iguales.
                        let _ = self.almacen.olvidar_zoom();
                        cola.cambiar_todos(
                            |t| t.tipo == Tipo::Grabacion && t.estado == Estado::EnCola,
                            |t| {
                                t.estado = Estado::Fallida;
                                t.mensaje = Some("La sesión de Zoom venció".to_owned());
                            },
                        );
                    }
                    (Estado::Fallida, Some(mensaje))
                }
            };
            cola.cambiar(id, |t| {
                t.estado = estado;
                t.mensaje = mensaje;
                t.velocidad = 0;
            });
        }
        self.mover();
    }

    async fn abrir_zoom(&self, pedido: &Pedido) -> Result<SesionZoom, String> {
        let credenciales = self.cola().credenciales.clone();
        SesionZoom::abrir(
            &self.almacen,
            credenciales.as_ref(),
            &pedido.temporal,
            || (self.avisar_ventana)(()),
        )
        .await
        .map_err(|e| e.to_string())
    }

    /// Avisa los cambios a la interfaz, a lo más uno cada [`RITMO`]. No termina.
    pub async fn informar(self: Arc<Self>) {
        let mut antes: HashMap<u64, (u64, f64)> = HashMap::new();
        let mut reloj = Instant::now();
        loop {
            self.avance.notified().await;
            sleep(RITMO).await;
            let paso = reloj.elapsed().max(RITMO).as_secs_f64();
            reloj = Instant::now();
            let cambiados: Vec<Trabajo> = {
                let mut cola = self.cola();
                let mut ahora = HashMap::new();
                for trabajo in cola.trabajos.values_mut() {
                    if trabajo.estado != Estado::EnCurso {
                        continue;
                    }
                    let (bytes, previa) = antes.get(&trabajo.id).copied().unwrap_or_default();
                    let medida = trabajo.recibidos.saturating_sub(bytes) as f64 / paso;
                    let velocidad = if previa == 0.0 {
                        medida
                    } else {
                        previa * 0.7 + medida * 0.3
                    };
                    trabajo.velocidad = velocidad as u64;
                    ahora.insert(trabajo.id, (trabajo.recibidos, velocidad));
                }
                antes = ahora;
                // Los que están en curso se avisan siempre: su velocidad cambia aunque no avancen.
                let mut ids = std::mem::take(&mut cola.cambios);
                ids.extend(antes.keys());
                ids.iter()
                    .filter_map(|id| cola.trabajos.get(id).cloned())
                    .collect()
            };
            if !antes.is_empty() {
                self.avance.notify_one();
            }
            if !cambiados.is_empty() {
                (self.avisar)(cambiados);
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn pedido(nombre: &str) -> Pedido {
        Pedido {
            tipo: Tipo::Material,
            curso: "Curso".to_owned(),
            nombre: nombre.to_owned(),
            destino: nombre.into(),
            // Un sitio ajeno falla sin tocar la red.
            url: "https://ejemplo.com/a.pdf".to_owned(),
            temporal: PathBuf::new(),
        }
    }

    async fn hasta(descargas: &Descargas, estado: Estado, cuantos: usize) {
        let listos = async {
            while descargas
                .trabajos()
                .iter()
                .filter(|t| t.estado == estado)
                .count()
                != cuantos
            {
                sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), listos)
            .await
            .expect("la cola no llegó al estado esperado");
    }

    #[tokio::test]
    async fn la_cola_no_repite_y_reintenta() {
        let almacen = Almacen::nuevo(std::path::Path::new("no-existe"));
        let descargas = Descargas::nuevas(almacen, |_| {}, |()| {}).unwrap();
        // Sin ceder el hilo, nada empezó todavía: el repetido sigue en la cola.
        let pedidos = vec![pedido("a"), pedido("b"), pedido("c")];
        assert_eq!(descargas.agregar(pedidos, 1, None), 3);
        assert_eq!(descargas.agregar(vec![pedido("a")], 1, None), 0);
        descargas.detener();
        assert!(
            descargas
                .trabajos()
                .iter()
                .all(|t| t.estado == Estado::Detenida)
        );

        let id = descargas.trabajos()[1].id;
        descargas.reintentar(Some(id), 2, None);
        hasta(&descargas, Estado::Fallida, 1).await;
        assert_eq!(descargas.trabajos()[1].estado, Estado::Fallida);
        descargas.reintentar(None, 2, None);
        hasta(&descargas, Estado::Fallida, 3).await;

        // Lo que falló vuelve a la cola con el mismo identificador.
        assert_eq!(descargas.agregar(vec![pedido("b")], 2, None), 1);
        assert_eq!(descargas.trabajos().len(), 3);
        hasta(&descargas, Estado::Fallida, 3).await;
        assert!(descargas.limpiar().is_empty());
    }
}
