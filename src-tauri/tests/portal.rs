//! Portal de mentira en este equipo: Edge oculto, captura del token y listado.
//! Abre Edge de verdad, por eso se corre a pedido: `cargo test --test portal -- --ignored`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;
use utpclass_downloader_lib::portal::listar;
use utpclass_downloader_lib::sesion::{Almacen, Portal};

fn token(marca: &str) -> String {
    let contenido = json!({"sub": "e1", "exp": chrono::Utc::now().timestamp() + 86_400});
    format!(
        "{marca}.{}.f",
        URL_SAFE_NO_PAD.encode(contenido.to_string())
    )
}

#[derive(Default)]
struct Estado {
    entradas: AtomicUsize,
    /// La API rechaza el primer token, como si lo hubieran revocado.
    revocado: AtomicBool,
    /// Edge devolvió la cookie de la vez anterior.
    recordado: AtomicBool,
}

fn responder(peticion: &str, estado: &Estado) -> (u16, &'static str, String) {
    let ruta = peticion.split(' ').nth(1).unwrap_or_default();
    let minusculas = peticion.to_lowercase();
    if ruta.starts_with("/student/courses") {
        let numero = estado.entradas.fetch_add(1, Ordering::SeqCst);
        if minusculas.contains("recuerdo=si") {
            estado.recordado.store(true, Ordering::SeqCst);
        }
        // Como el portal: con el agente «Headless» no llama a la API.
        let pagina = format!(
            "<script>if(!navigator.userAgent.includes('Headless'))fetch('/arranque',{{headers:{{Authorization:'Bearer {}','X-Portal':'si'}}}})</script>",
            token(&format!("t{numero}"))
        );
        return (
            200,
            "text/html\r\nSet-Cookie: recuerdo=si; Max-Age=3600",
            pagina,
        );
    }
    let json = "application/json";
    if ruta == "/arranque" {
        return (200, json, "{}".into());
    }
    if !minusculas.contains("x-portal: si")
        || (estado.revocado.load(Ordering::SeqCst) && minusculas.contains("bearer t0."))
    {
        return (401, json, "{}".into());
    }
    let cuerpo = match ruta {
        "/learning/student/e1/dashboard-courses" => json!({"data": [
            {"courseId": "c1", "sectionId": "s1", "name": "Uno", "period": "2263"},
            {"courseId": "c2", "sectionId": "s2", "name": "Dos", "period": "2263"},
        ]}),
        "/course/student/courses/c1/sections/s1/full" => json!({"data": {"unities": null}}),
        "/course/student/video-conference/meeting?courseId=c1&sectionId=s1" => {
            json!({"data": null})
        }
        _ => return (500, json, "{}".into()),
    };
    (200, json, cuerpo.to_string())
}

async fn servir(estado: Arc<Estado>) -> Url {
    let escucha = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = Url::parse(&format!("http://{}", escucha.local_addr().unwrap())).unwrap();
    tokio::spawn(async move {
        while let Ok((mut canal, _)) = escucha.accept().await {
            let estado = Arc::clone(&estado);
            tokio::spawn(async move {
                let mut leido = Vec::new();
                let mut parte = [0; 4096];
                while !leido.windows(4).any(|v| v == b"\r\n\r\n") {
                    match canal.read(&mut parte).await {
                        Ok(n) if n > 0 => leido.extend_from_slice(&parte[..n]),
                        _ => return,
                    }
                }
                let (codigo, tipo, cuerpo) = responder(&String::from_utf8_lossy(&leido), &estado);
                let respuesta = format!(
                    "HTTP/1.1 {codigo} X\r\nContent-Type: {tipo}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{cuerpo}",
                    cuerpo.len()
                );
                let _ = canal.write_all(respuesta.as_bytes()).await;
            });
        }
    });
    base
}

#[tokio::test]
#[ignore = "abre Edge"]
async fn inicia_sesion_oculto_y_se_recupera_de_un_token_revocado() {
    let estado = Arc::new(Estado::default());
    estado.revocado.store(true, Ordering::SeqCst);
    let base = servir(Arc::clone(&estado)).await;
    let portal = Portal {
        inicio: base.join("/student/courses").unwrap(),
        api: base,
        login: Vec::new(),
    };
    let datos = std::env::temp_dir().join(format!("utpclass-prueba-{}", std::process::id()));
    let almacen = Almacen::nuevo(&datos);

    let listado = listar(&almacen, &portal, None, |_| {}).await.unwrap();
    assert_eq!(listado.cursos.len(), 2);
    assert_eq!(listado.cursos[0].nombre, "Uno");
    assert!(!listado.cursos[0].error);
    assert!(listado.cursos[1].error, "su contenido respondió 500");
    assert_eq!(estado.entradas.load(Ordering::SeqCst), 2);

    assert!(
        estado.recordado.load(Ordering::SeqCst),
        "se perdieron las cookies al cerrar Edge"
    );

    // Con el token guardado no vuelve a abrir el navegador.
    listar(&almacen, &portal, Some(&listado), |_| {})
        .await
        .unwrap();
    assert_eq!(estado.entradas.load(Ordering::SeqCst), 2);

    almacen.cerrar().unwrap();
    std::fs::remove_dir(&datos).unwrap();
}
