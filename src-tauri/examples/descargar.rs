//! Prueba real de las descargas con la sesión que dejó guardada la app: tres materiales y una
//! grabación (o las que se pidan), en la carpeta indicada. No muestra nombres ni direcciones.
//! Uso: `cargo run --example descargar -- <carpeta de datos> <carpeta de prueba> [grabaciones]`

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::Value;
use utpclass_downloader_lib::descargas::{Descargas, Estado, Pedido, Tipo};
use utpclass_downloader_lib::portal::listar;
use utpclass_downloader_lib::sesion::{Almacen, Portal};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut rutas = std::env::args_os().skip(1).map(PathBuf::from);
    let datos = rutas.next().ok_or("Falta la carpeta de datos")?;
    let base = rutas.next().ok_or("Falta la carpeta de prueba")?;
    let cuantas = rutas
        .next()
        .and_then(|n| n.to_str()?.parse().ok())
        .unwrap_or(1);
    let almacen = Almacen::nuevo(&datos);
    let listado = listar(&almacen, &Portal::utp(), None, None, |_| {}).await?;
    let pedido = |tipo, nombre: &str, url: &str| Pedido {
        tipo,
        curso: String::new(),
        nombre: nombre.to_owned(),
        destino: base.join(nombre),
        url: url.to_owned(),
        temporal: base.join(".utpclass-parciales"),
    };
    let materiales = listado.cursos.iter().flat_map(|c| &c.materiales).take(3);
    let mut pedidos: Vec<Pedido> = materiales
        .enumerate()
        .map(|(i, m)| pedido(Tipo::Material, &format!("material-{i}"), &m.url))
        .collect();
    let grabaciones = listado.cursos.iter().filter_map(|c| c.videos.last());
    pedidos.extend(
        grabaciones
            .take(cuantas)
            .enumerate()
            .map(|(i, g)| pedido(Tipo::Grabacion, &format!("grabacion-{i}.mp4"), &g.url)),
    );

    let descargas = Descargas::nuevas(almacen, |_| {}, |()| println!("Se abrió Edge"))?;
    tokio::spawn(std::sync::Arc::clone(&descargas).informar());
    let inicio = Instant::now();
    descargas.agregar(pedidos, 4, None);
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let trabajos = descargas.trabajos();
        for trabajo in &trabajos {
            let v: Value = serde_json::to_value(trabajo)?;
            println!(
                "{:>4.0?} {} {} de {} a {}/s {}",
                inicio.elapsed(),
                v["estado"],
                v["recibidos"],
                v["total"],
                v["velocidad"],
                v["mensaje"]
            );
        }
        if trabajos
            .iter()
            .all(|t| !matches!(t.estado, Estado::EnCola | Estado::EnCurso))
        {
            break;
        }
    }
    // Deja que se cierre Edge.
    tokio::time::sleep(Duration::from_secs(7)).await;
    Ok(())
}
