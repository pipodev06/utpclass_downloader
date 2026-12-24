//! Lectura de las respuestas de la API. Cualquier campo puede llegar `null` o faltar.

use serde_json::Value;

/// Curso tal como lo entrega la API, con el periodo todavía en código.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Curso {
    pub nombre: String,
    pub course_id: String,
    pub section_id: String,
    pub periodo: String,
}

/// Contenido de un curso junto con la semana de su tema.
#[derive(Debug, Clone, Copy)]
pub struct Elemento<'a> {
    pub semana: u32,
    datos: &'a Value,
}

/// Texto de un campo; vacío si falta o no es texto.
pub(super) fn texto<'a>(valor: &'a Value, campo: &str) -> &'a str {
    valor.get(campo).and_then(Value::as_str).unwrap_or_default()
}

pub(super) fn lista<'a>(valor: &'a Value, campo: &str) -> &'a [Value] {
    valor
        .get(campo)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

impl<'a> Elemento<'a> {
    pub fn tipo(&self) -> String {
        texto(self.datos, "type").to_uppercase()
    }

    pub fn campo(&self, nombre: &str) -> &'a str {
        texto(self.datos, nombre)
    }

    pub fn metadatos(&self) -> &'a Value {
        self.datos.get("metadata").unwrap_or(&Value::Null)
    }
}

fn numero(valor: &Value) -> u32 {
    valor
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .or_else(|| valor.as_str()?.trim().parse().ok())
        .unwrap_or(0)
}

/// Lista de cursos; llega como arreglo o dentro de `data`. Descarta los que no traen sus ids.
pub fn cursos(respuesta: &Value) -> Vec<Curso> {
    let items = match respuesta {
        Value::Array(items) => items.as_slice(),
        otro => lista(otro, "data"),
    };
    items
        .iter()
        .filter_map(|c| {
            let (course_id, section_id) = (texto(c, "courseId"), texto(c, "sectionId"));
            if course_id.is_empty() || section_id.is_empty() {
                return None;
            }
            let periodo = match c.get("period") {
                Some(Value::String(p)) => p.clone(),
                Some(Value::Number(p)) => p.to_string(),
                _ => String::new(),
            };
            Some(Curso {
                nombre: c
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("sin_nombre")
                    .to_owned(),
                course_id: course_id.to_owned(),
                section_id: section_id.to_owned(),
                periodo,
            })
        })
        .collect()
}

/// Aplana unidades, temas y contenidos de la respuesta `/full`.
pub fn elementos(respuesta: &Value) -> Vec<Elemento<'_>> {
    let datos = respuesta.get("data").unwrap_or(&Value::Null);
    lista(datos, "unities")
        .iter()
        .flat_map(|unidad| lista(unidad, "themes"))
        .flat_map(|tema| {
            let semana = tema.get("weekNumber").map_or(0, numero);
            lista(tema, "contents")
                .iter()
                .map(move |datos| Elemento { semana, datos })
        })
        .collect()
}

/// Grabaciones de la respuesta `/meeting`.
pub fn reuniones(respuesta: &Value) -> &[Value] {
    respuesta
        .get("data")
        .map_or(&[], |d| lista(d, "listVideoConferenceResponse"))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    #[test]
    fn lee_cursos_en_ambas_formas() {
        let curso = json!({"courseId": "c", "sectionId": "s", "name": "Cálculo", "period": 2263});
        let sin_id = json!({"courseId": "c", "sectionId": null});
        for respuesta in [json!([curso, sin_id, null]), json!({"data": [curso]})] {
            let leidos = cursos(&respuesta);
            assert_eq!(leidos.len(), 1);
            assert_eq!(leidos[0].periodo, "2263");
        }
        assert!(cursos(&json!({"data": null})).is_empty());
    }

    #[test]
    fn tolera_null_en_cada_nivel() {
        for respuesta in [
            json!(null),
            json!({"data": null}),
            json!({"data": {"unities": null}}),
            json!({"data": {"unities": [null, {"themes": null}]}}),
            json!({"data": {"unities": [{"themes": [null, {"contents": null}]}]}}),
        ] {
            assert!(elementos(&respuesta).is_empty());
            assert!(reuniones(&respuesta).is_empty());
        }
    }
}
