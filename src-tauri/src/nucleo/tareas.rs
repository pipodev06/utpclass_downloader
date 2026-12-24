use std::collections::HashMap;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use serde::{Deserialize, Serialize};

use super::contenido::{Curso, Elemento, texto};

const PORTAL: &str = "https://class.utp.edu.pe";
const HORAS_URGENTE: i64 = 48;
const DIAS_NUEVA: i64 = 3;
const FORMATO_VISTO: &str = "%Y-%m-%dT%H:%M";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EstadoTarea {
    #[serde(rename = "NOT_DELIVERED")]
    Pendiente,
    #[serde(rename = "SCHEDULED")]
    Programada,
    #[serde(rename = "OUT_OF_DATE")]
    Vencida,
    #[serde(rename = "DELIVERED")]
    Entregada,
    /// Estado que la API todavía no usaba al escribir esto.
    #[serde(other, rename = "DESCONOCIDO")]
    Desconocido,
}

impl EstadoTarea {
    fn de_api(estado: &str) -> Self {
        match estado {
            "NOT_DELIVERED" => Self::Pendiente,
            "SCHEDULED" => Self::Programada,
            "OUT_OF_DATE" => Self::Vencida,
            "DELIVERED" => Self::Entregada,
            _ => Self::Desconocido,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tarea {
    pub id: String,
    pub curso: String,
    pub tipo: String,
    pub titulo: String,
    pub estado: EstadoTarea,
    pub calificada: bool,
    pub desde: String,
    pub vence: String,
    pub url: String,
    /// Cuándo apareció por primera vez; vacío si ya estaba en el primer listado.
    #[serde(default)]
    pub visto: String,
}

/// Fecha del portal, en hora de Lima. `None` si falta o no se entiende.
pub fn fecha_portal(texto: &str) -> Option<NaiveDateTime> {
    let limpio: String = texto
        .trim()
        .replace('Z', "")
        .replace('T', " ")
        .chars()
        .take(19)
        .collect();
    ["%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"]
        .iter()
        .find_map(|formato| NaiveDateTime::parse_from_str(&limpio, formato).ok())
        .or_else(|| {
            let dia = NaiveDate::parse_from_str(&limpio, "%Y-%m-%d").ok()?;
            Some(dia.and_time(NaiveTime::MIN))
        })
}

impl Tarea {
    /// Pendiente que vence dentro de las próximas 48 horas.
    pub fn es_urgente(&self, ahora: NaiveDateTime) -> bool {
        self.estado == EstadoTarea::Pendiente
            && fecha_portal(&self.vence).is_some_and(|vence| {
                let restan = vence - ahora;
                TimeDelta::zero() <= restan && restan < TimeDelta::hours(HORAS_URGENTE)
            })
    }

    /// Pendiente con la fecha límite ya pasada.
    pub fn es_pasada(&self, ahora: NaiveDateTime) -> bool {
        self.estado == EstadoTarea::Pendiente
            && fecha_portal(&self.vence).is_some_and(|vence| vence < ahora)
    }

    pub fn es_nueva(&self, ahora: NaiveDateTime) -> bool {
        fecha_portal(&self.visto).is_some_and(|visto| ahora - visto < TimeDelta::days(DIAS_NUEVA))
    }
}

/// Tareas, evaluaciones y foros calificados de un curso.
pub fn tareas(elementos: &[Elemento], curso: &Curso) -> Vec<Tarea> {
    elementos
        .iter()
        .filter_map(|elemento| {
            let meta = elemento.metadatos();
            let calificada = meta
                .get("isQualified")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            let (tipo, ruta) = match elemento.tipo().as_str() {
                "HOMEWORK" => ("Tarea", "homework"),
                "EVALUATION" => ("Evaluación", "evaluation"),
                "FORUM" if calificada => ("Foro", "forum"),
                _ => return None,
            };
            let id = elemento.campo("contentId");
            // Con `contentId` en lugar de `activityId`, el portal no carga la página.
            let actividad = match texto(meta, "activityId") {
                "" => id,
                actividad => actividad,
            };
            Some(Tarea {
                id: id.to_owned(),
                curso: curso.nombre.clone(),
                tipo: tipo.to_owned(),
                titulo: elemento.campo("title").trim().to_owned(),
                estado: EstadoTarea::de_api(texto(meta, "status")),
                calificada,
                desde: elemento.campo("visibleFrom").to_owned(),
                vence: elemento.campo("visibleTo").to_owned(),
                url: format!(
                    "{PORTAL}/student/courses/{}/section/{seccion}/learnv2/week/{}/unit/{seccion}\
                     /theme/{}/content/{id}/{ruta}/{actividad}",
                    curso.course_id,
                    elemento.semana,
                    elemento.campo("themeId"),
                    seccion = curso.section_id,
                ),
                visto: String::new(),
            })
        })
        .collect()
}

/// Completa `visto` comparando con el listado anterior; sin anterior, ninguna es nueva.
pub fn marcar_vistas<'a>(
    actuales: impl IntoIterator<Item = &'a mut Tarea>,
    anteriores: Option<&[&Tarea]>,
    ahora: NaiveDateTime,
) {
    let Some(anteriores) = anteriores else {
        return;
    };
    let vistos: HashMap<&str, &str> = anteriores
        .iter()
        .map(|t| (t.id.as_str(), t.visto.as_str()))
        .collect();
    let ahora = ahora.format(FORMATO_VISTO).to_string();
    for tarea in actuales.into_iter().filter(|t| !t.id.is_empty()) {
        tarea.visto = vistos
            .get(tarea.id.as_str())
            .map_or_else(|| ahora.clone(), |v| (*v).to_owned());
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn tarea(id: &str, estado: EstadoTarea, vence: &str, visto: &str) -> Tarea {
        Tarea {
            id: id.into(),
            curso: "Curso".into(),
            tipo: "Tarea".into(),
            titulo: "Título".into(),
            estado,
            calificada: false,
            desde: String::new(),
            vence: vence.into(),
            url: String::new(),
            visto: visto.into(),
        }
    }

    fn ahora() -> NaiveDateTime {
        fecha_portal("2026-11-15 12:00:00").unwrap()
    }

    #[test]
    fn entiende_los_formatos_del_portal() {
        let esperado = fecha_portal("2026-11-15 23:59:59");
        assert!(esperado.is_some());
        for texto in [
            "2026-11-15 23:59:59.000",
            "2026-11-15T23:59:59Z",
            "2026-11-15T23:59:59.000Z",
        ] {
            assert_eq!(fecha_portal(texto), esperado, "texto {texto:?}");
        }
        assert_eq!(fecha_portal(""), None);
        assert_eq!(fecha_portal("mañana"), None);
    }

    #[test]
    fn distingue_urgentes_de_pasadas() {
        use EstadoTarea::{Entregada, Pendiente};
        for (estado, vence, urgente, pasada) in [
            (Pendiente, "2026-11-15 12:00:00", true, false),
            (Pendiente, "2026-11-17 11:59:59", true, false),
            (Pendiente, "2026-11-17 12:00:00", false, false),
            (Pendiente, "2026-11-15 11:59:59", false, true),
            (Pendiente, "", false, false),
            (Entregada, "2026-11-16 12:00:00", false, false),
        ] {
            let t = tarea("1", estado, vence, "");
            assert_eq!(
                (t.es_urgente(ahora()), t.es_pasada(ahora())),
                (urgente, pasada),
                "{vence}"
            );
        }
    }

    #[test]
    fn marca_nuevas_solo_si_hay_listado_anterior() {
        let mut actuales = [
            tarea("vieja", EstadoTarea::Pendiente, "", ""),
            tarea("nueva", EstadoTarea::Pendiente, "", ""),
        ];
        marcar_vistas(&mut actuales, None, ahora());
        assert!(actuales.iter().all(|t| !t.es_nueva(ahora())));

        let anterior = tarea("vieja", EstadoTarea::Pendiente, "", "");
        marcar_vistas(&mut actuales, Some(&[&anterior]), ahora());
        assert!(!actuales[0].es_nueva(ahora()));
        assert_eq!(actuales[1].visto, "2026-11-15T12:00");
        assert!(actuales[1].es_nueva(ahora()));
        assert!(!actuales[1].es_nueva(ahora() + TimeDelta::days(3)));
    }
}
