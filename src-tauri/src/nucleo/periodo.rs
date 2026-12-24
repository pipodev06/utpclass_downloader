use super::nombres::sanitizar;

/// Convierte el código de periodo de la API en una etiqueta: `2263` es `2026-II`.
pub fn etiqueta_periodo(codigo: &str) -> String {
    if codigo == "9999" {
        return "Otros".to_owned();
    }
    if let [b'2', b'2', anio @ b'0'..=b'9', ciclo @ (b'2' | b'3')] = codigo.as_bytes() {
        let romano = if *ciclo == b'2' { "I" } else { "II" };
        return format!("202{}-{romano}", char::from(*anio));
    }
    sanitizar(codigo)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn convierte_codigos() {
        for (codigo, esperado) in [
            ("2263", "2026-II"),
            ("2262", "2026-I"),
            ("2253", "2025-II"),
            ("9999", "Otros"),
            ("2264", "2264"),
            ("a/b", "a_b"),
            ("", "_"),
        ] {
            assert_eq!(etiqueta_periodo(codigo), esperado, "código {codigo:?}");
        }
    }
}
