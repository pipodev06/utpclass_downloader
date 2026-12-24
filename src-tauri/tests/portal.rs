//! Portal, Zoom y Microsoft de mentira en este equipo, con Edge oculto de verdad.
//! Se corre a pedido: `cargo test --test portal -- --ignored`.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;
use utpclass_downloader_lib::portal::{ErrorListado, listar};
use utpclass_downloader_lib::sesion::{Almacen, Credenciales, ErrorSesion, Portal, Zoom};

const HTML: &str = "text/html; charset=utf-8";
const JSON: &str = "application/json";
/// Con comillas y barras, para comprobar que llega intacta.
const CLAVE: &str = r#"a"b\c'ñ</script>"#;
const CLAVE_EN_FORMULARIO: &str = "a%22b%5Cc%27%C3%B1%3C%2Fscript%3E";

#[derive(Default)]
struct Estado {
    entradas: AtomicUsize,
    envios: AtomicUsize,
    /// La API rechaza el primer token, como si lo hubieran revocado.
    revocado: AtomicBool,
}

struct Respuesta(&'static str, &'static str, String);

fn pagina(cuerpo: impl Into<String>) -> Respuesta {
    Respuesta("200 OK", HTML, cuerpo.into())
}

fn token(marca: &str) -> String {
    let contenido = json!({"sub": "e1", "exp": chrono::Utc::now().timestamp() + 86_400});
    format!(
        "{marca}.{}.f",
        URL_SAFE_NO_PAD.encode(contenido.to_string())
    )
}

fn portal(ruta: &str, peticion: &str, estado: &Estado) -> Respuesta {
    let minusculas = peticion.to_lowercase();
    if ruta.starts_with("/entrar") {
        estado.envios.fetch_add(1, Ordering::SeqCst);
        let bien = ruta.contains("username=u1&") && ruta.contains(CLAVE_EN_FORMULARIO);
        return if bien {
            Respuesta(
                "302 Found\r\nSet-Cookie: dentro=si; Max-Age=3600; Path=/\r\nLocation: /student/courses",
                HTML,
                String::new(),
            )
        } else {
            Respuesta(
                "302 Found\r\nLocation: /student/courses",
                HTML,
                String::new(),
            )
        };
    }
    if ruta.starts_with("/student/courses") {
        if !minusculas.contains("dentro=si") {
            return pagina(
                "<form action=/entrar><input id=username name=username><input type=password name=password><input type=submit></form>",
            );
        }
        let numero = estado.entradas.fetch_add(1, Ordering::SeqCst);
        // Como el portal: con el agente «Headless» no llama a la API.
        return pagina(format!(
            "<script>if(!navigator.userAgent.includes('Headless'))fetch('/arranque',{{headers:{{Authorization:'Bearer {}','X-Portal':'si'}}}})</script>",
            token(&format!("t{numero}"))
        ));
    }
    let vacio = |estado| Respuesta(estado, JSON, "{}".into());
    if ruta == "/arranque" {
        return vacio("200 OK");
    }
    if !minusculas.contains("x-portal: si")
        || (estado.revocado.load(Ordering::SeqCst) && minusculas.contains("bearer t0."))
    {
        return vacio("401 No");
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
        _ => return vacio("500 Error"),
    };
    Respuesta("200 OK", JSON, cuerpo.to_string())
}

/// `microsoft` es el otro servidor, con el origen que la app espera para el login.
fn zoom(ruta: &str, peticion: &str, microsoft: &str) -> Respuesta {
    let dentro = peticion.to_lowercase().contains("zoom=si");
    match ruta {
        "/rec/1" if dentro => pagina("grabación"),
        "/rec/1" => pagina("<script>setTimeout(()=>location='/signin',500)</script>"),
        "/web/sso/login" => pagina(format!(
            "<button onclick=\"location='{microsoft}/correo'\">Continue</button>"
        )),
        // Como Zoom: la sesión recién queda cuando esta página termina.
        "/saml/SSO" => pagina("<script>setTimeout(()=>location='/vuelta',1500)</script>"),
        "/vuelta" => Respuesta(
            "302 Found\r\nSet-Cookie: zoom=si; Max-Age=3600; Path=/\r\nLocation: /profile",
            HTML,
            String::new(),
        ),
        _ => pagina("otra"),
    }
}

/// Como Microsoft: correo y contraseña en la misma página, con la contraseña oculta al inicio.
fn microsoft(zoom: &str) -> Respuesta {
    let clave = json!(CLAVE).to_string().replace("</", "<\\/");
    pagina(format!(
        r#"<input name=loginfmt><input name=passwd type=password aria-hidden=true>
<div id=passwordError style=display:none>mal</div><input type=button id=idBtn_Back value=No style=display:none>
<input type=button id=idSIButton9 value=Siguiente style=display:none>
<div id=cuentas><div role=button data-test-id=otra@utp.edu.pe>otra</div>
<div role=button data-test-id=U1@utp.edu.pe id=suya>u1</div><div role=button id=otherTile>Otra</div></div><script>
let paso = 0; const e = (s) => document.querySelector(s);
suya.onclick = () => {{ cuentas.remove(); idSIButton9.style.display = ''; }};
idSIButton9.onclick = () => {{
  if (paso === 0) {{
    if (e('[name=loginfmt]').value !== 'u1@utp.edu.pe') return;
    e('[name=loginfmt]').style.display = 'none'; e('[name=passwd]').removeAttribute('aria-hidden'); paso = 1;
  }} else if (paso === 1) {{
    if (e('[name=passwd]').value !== {clave}) {{ passwordError.style.display = ''; return; }}
    e('[name=passwd]').style.display = 'none'; idBtn_Back.style.display = ''; paso = 2;
  }} else location = '{zoom}/saml/SSO';
}};</script>"#
    ))
}

async fn escuchar() -> (TcpListener, String) {
    let escucha = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", escucha.local_addr().unwrap());
    (escucha, base)
}

fn servir(
    escucha: TcpListener,
    responder: impl Fn(&str, &str) -> Respuesta + Send + Sync + 'static,
) {
    let responder = Arc::new(responder);
    tokio::spawn(async move {
        while let Ok((mut canal, _)) = escucha.accept().await {
            let responder = Arc::clone(&responder);
            tokio::spawn(async move {
                let mut leido = Vec::new();
                let mut parte = [0; 4096];
                while !leido.windows(4).any(|v| v == b"\r\n\r\n") {
                    match canal.read(&mut parte).await {
                        Ok(n) if n > 0 => leido.extend_from_slice(&parte[..n]),
                        _ => return,
                    }
                }
                let peticion = String::from_utf8_lossy(&leido);
                let ruta = peticion.split(' ').nth(1).unwrap_or_default();
                let Respuesta(estado, tipo, cuerpo) = responder(ruta, &peticion);
                let respuesta = format!(
                    "HTTP/1.1 {estado}\r\nContent-Type: {tipo}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{cuerpo}",
                    cuerpo.len()
                );
                let _ = canal.write_all(respuesta.as_bytes()).await;
            });
        }
    });
}

fn carpeta(nombre: &str) -> (PathBuf, Almacen) {
    let datos =
        std::env::temp_dir().join(format!("utpclass-prueba-{nombre}-{}", std::process::id()));
    let almacen = Almacen::nuevo(&datos);
    (datos, almacen)
}

#[tokio::test]
#[ignore = "abre Edge"]
async fn entra_al_portal_y_se_recupera_de_un_token_revocado() {
    let estado = Arc::new(Estado::default());
    estado.revocado.store(true, Ordering::SeqCst);
    let (escucha, base) = escuchar().await;
    let compartido = Arc::clone(&estado);
    servir(escucha, move |ruta, peticion| {
        portal(ruta, peticion, &compartido)
    });
    let base = Url::parse(&base).unwrap();
    let direcciones = Portal {
        inicio: base.join("/student/courses").unwrap(),
        api: base.clone(),
        login: vec![base],
    };
    let (datos, almacen) = carpeta("portal");

    let sin_datos = listar(&almacen, &direcciones, None, None, |_| {}).await;
    assert!(matches!(
        sin_datos,
        Err(ErrorListado::Sesion(ErrorSesion::FaltanDatos))
    ));

    let mala = Credenciales::nuevas("u1", "otra");
    let rechazada = listar(&almacen, &direcciones, mala.as_ref(), None, |_| {}).await;
    assert!(matches!(
        rechazada,
        Err(ErrorListado::Sesion(ErrorSesion::Rechazada(_)))
    ));
    assert_eq!(estado.envios.load(Ordering::SeqCst), 1, "no insiste");

    let buena = Credenciales::nuevas("u1", CLAVE);
    let listado = listar(&almacen, &direcciones, buena.as_ref(), None, |_| {})
        .await
        .unwrap();
    assert_eq!(listado.cursos.len(), 2);
    assert_eq!(listado.cursos[0].nombre, "Uno");
    assert!(!listado.cursos[0].error);
    assert!(listado.cursos[1].error, "su contenido respondió 500");
    // El token revocado obligó a entrar otra vez, y bastaron las cookies.
    assert_eq!(estado.entradas.load(Ordering::SeqCst), 2);
    assert_eq!(estado.envios.load(Ordering::SeqCst), 2);

    // Con el token guardado no vuelve a abrir el navegador.
    listar(&almacen, &direcciones, None, Some(&listado), |_| {})
        .await
        .unwrap();
    assert_eq!(estado.entradas.load(Ordering::SeqCst), 2);

    almacen.cerrar().unwrap();
    std::fs::remove_dir(&datos).unwrap();
}

#[tokio::test]
#[ignore = "abre Edge"]
async fn entra_a_zoom_con_microsoft() {
    let (escucha_zoom, base_zoom) = escuchar().await;
    let (escucha_microsoft, base_microsoft) = escuchar().await;
    let direcciones = Zoom {
        sso: Url::parse(&format!("{base_zoom}/web/sso/login")).unwrap(),
        microsoft: Url::parse(&base_microsoft).unwrap(),
    };
    let prueba = Url::parse(&format!("{base_zoom}/rec/1")).unwrap();
    servir(escucha_zoom, move |ruta, peticion| {
        zoom(ruta, peticion, &base_microsoft)
    });
    servir(escucha_microsoft, move |_, _| microsoft(&base_zoom));
    let (datos, almacen) = carpeta("zoom");

    let entrar = async |credenciales: Option<Credenciales>| {
        almacen
            .entrar_zoom(&direcciones, &prueba, credenciales.as_ref(), || {
                panic!("abrió la ventana")
            })
            .await
    };
    assert!(matches!(entrar(None).await, Err(ErrorSesion::FaltanDatos)));
    assert!(matches!(
        entrar(Credenciales::nuevas("u1", "otra")).await,
        Err(ErrorSesion::Rechazada(_))
    ));
    entrar(Credenciales::nuevas("u1", CLAVE)).await.unwrap();
    // La sesión quedó en el perfil: ya no hacen falta los datos.
    entrar(None).await.unwrap();

    almacen.cerrar().unwrap();
    std::fs::remove_dir(&datos).unwrap();
}
