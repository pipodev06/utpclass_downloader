//! Descarga directa de un material. Los archivos están en S3 y se bajan sin la sesión.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::{Client, StatusCode, redirect};
use tokio::time::sleep;

use super::{Fallo, Pedido};
use crate::nucleo::disco::marcar_de_internet;
use crate::nucleo::nombres::{HOSTS_ARCHIVOS, url_permitida};

const ESPERAS_REINTENTO: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(8)];
const REDIRECCIONES: usize = 5;

pub(super) fn cliente() -> Result<Client, reqwest::Error> {
    Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .read_timeout(Duration::from_secs(60))
        .redirect(redirect::Policy::custom(|salto| {
            if salto.previous().len() > REDIRECCIONES
                || !url_permitida(salto.url().as_str(), HOSTS_ARCHIVOS)
            {
                salto.stop()
            } else {
                salto.follow()
            }
        }))
        .build()
}

pub(super) async fn bajar(
    cliente: &Client,
    pedido: &Pedido,
    avance: &impl Fn(u64, Option<u64>),
) -> Result<(), Fallo> {
    // El listado sale de un archivo que pudo ser editado.
    if !url_permitida(&pedido.url, HOSTS_ARCHIVOS) {
        return Err(Fallo::Definitivo("El enlace no es de la UTP".to_owned()));
    }
    for espera in ESPERAS_REINTENTO {
        match intentar(cliente, &pedido.url, &pedido.destino, avance).await {
            Err(Fallo::Temporal(_)) => sleep(espera).await,
            otro => return otro,
        }
    }
    intentar(cliente, &pedido.url, &pedido.destino, avance).await
}

/// Archivo a medio bajar: se borra si no llega a terminar, aunque se corte la descarga.
struct Parcial {
    archivo: Option<BufWriter<File>>,
    ruta: PathBuf,
}

impl Parcial {
    fn crear(destino: &Path) -> std::io::Result<Self> {
        if let Some(carpeta) = destino.parent() {
            std::fs::create_dir_all(carpeta)?;
        }
        let mut ruta = destino.as_os_str().to_owned();
        ruta.push(".part");
        let ruta = PathBuf::from(ruta);
        Ok(Self {
            archivo: Some(BufWriter::with_capacity(1 << 18, File::create(&ruta)?)),
            ruta,
        })
    }

    fn escribir(&mut self, datos: &[u8]) -> std::io::Result<()> {
        self.archivo.as_mut().map_or(Ok(()), |a| a.write_all(datos))
    }

    fn terminar(mut self, destino: &Path) -> std::io::Result<()> {
        if let Some(mut archivo) = self.archivo.take() {
            archivo.flush()?;
        }
        std::fs::rename(&self.ruta, destino)
    }
}

impl Drop for Parcial {
    fn drop(&mut self) {
        // Windows no borra un archivo abierto.
        self.archivo = None;
        let _ = std::fs::remove_file(&self.ruta);
    }
}

fn de_red(error: &reqwest::Error) -> Fallo {
    Fallo::Temporal(
        if error.is_timeout() {
            "El servidor dejó de responder"
        } else {
            "Se cortó la conexión"
        }
        .to_owned(),
    )
}

pub(super) fn de_disco(error: &std::io::Error) -> Fallo {
    Fallo::Definitivo(match error.kind() {
        std::io::ErrorKind::StorageFull => "No queda espacio en el disco".to_owned(),
        std::io::ErrorKind::PermissionDenied => {
            "Windows no dejó escribir el archivo. ¿Está abierto?".to_owned()
        }
        std::io::ErrorKind::NotFound => "No se encontró la carpeta de descargas".to_owned(),
        _ => format!("No se pudo guardar: {error}"),
    })
}

async fn intentar(
    cliente: &Client,
    url: &str,
    destino: &Path,
    avance: &impl Fn(u64, Option<u64>),
) -> Result<(), Fallo> {
    let mut respuesta = cliente.get(url).send().await.map_err(|e| de_red(&e))?;
    let estado = respuesta.status();
    if !estado.is_success() {
        return Err(match estado {
            StatusCode::TOO_MANY_REQUESTS => {
                Fallo::Temporal("El servidor pidió esperar".to_owned())
            }
            e if e.is_server_error() => Fallo::Temporal(format!("El servidor falló ({e})")),
            StatusCode::FORBIDDEN | StatusCode::NOT_FOUND | StatusCode::GONE => {
                Fallo::Definitivo("El enlace ya no sirve. Actualiza los cursos".to_owned())
            }
            e => Fallo::Definitivo(format!("El servidor respondió {e}")),
        });
    }
    let total = respuesta.content_length();
    let mut parcial = Parcial::crear(destino).map_err(|e| de_disco(&e))?;
    let mut recibidos = 0;
    avance(0, total);
    while let Some(trozo) = respuesta.chunk().await.map_err(|e| de_red(&e))? {
        parcial.escribir(&trozo).map_err(|e| de_disco(&e))?;
        recibidos += trozo.len() as u64;
        avance(recibidos, total);
    }
    if recibidos == 0 {
        return Err(Fallo::Temporal("El archivo llegó vacío".to_owned()));
    }
    parcial.terminar(destino).map_err(|e| de_disco(&e))?;
    // Es una precaución extra: en discos sin NTFS no se puede marcar.
    let _ = marcar_de_internet(destino, url);
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// Responde cada pedido con la siguiente respuesta de la lista.
    async fn servidor(respuestas: Vec<&'static str>) -> (String, Arc<AtomicUsize>) {
        let escucha = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/a.pdf", escucha.local_addr().unwrap());
        let pedidos = Arc::new(AtomicUsize::new(0));
        let cuenta = Arc::clone(&pedidos);
        tokio::spawn(async move {
            for respuesta in respuestas {
                let (mut canal, _) = escucha.accept().await.unwrap();
                cuenta.fetch_add(1, Ordering::SeqCst);
                let _ = canal.read(&mut [0; 4096]).await;
                let _ = canal.write_all(respuesta.as_bytes()).await;
            }
        });
        (base, pedidos)
    }

    fn carpeta(nombre: &str) -> PathBuf {
        let ruta = std::env::temp_dir().join(format!("utp-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ruta);
        ruta
    }

    #[tokio::test]
    async fn baja_y_marca_el_archivo() {
        let (url, _) = servidor(vec![
            "HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nhola",
        ])
        .await;
        let base = carpeta("baja");
        let destino = base.join("Semana 01").join("Guía.pdf");
        let avances = Mutex::new(Vec::new());
        intentar(&Client::new(), &url, &destino, &|r, t| {
            avances.lock().unwrap().push((r, t));
        })
        .await
        .unwrap();
        assert_eq!(std::fs::read(&destino).unwrap(), b"hola");
        assert_eq!(avances.lock().unwrap().last(), Some(&(4, Some(4))));
        assert_eq!(
            std::fs::read_dir(destino.parent().unwrap())
                .unwrap()
                .count(),
            1
        );
        let mut marca = destino.as_os_str().to_owned();
        marca.push(":Zone.Identifier");
        assert!(std::fs::read_to_string(marca).unwrap().contains("ZoneId=3"));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[tokio::test]
    async fn no_deja_archivos_a_medias() {
        let casos = [
            (
                "HTTP/1.1 200 OK\r\nContent-Length: 9\r\nConnection: close\r\n\r\nhola",
                true,
            ),
            (
                "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                true,
            ),
            (
                "HTTP/1.1 503 X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                true,
            ),
            (
                "HTTP/1.1 403 X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                false,
            ),
        ];
        let base = carpeta("medias");
        for (respuesta, temporal) in casos {
            let (url, _) = servidor(vec![respuesta]).await;
            let fallo = intentar(&Client::new(), &url, &base.join("a.pdf"), &|_, _| {}).await;
            assert_eq!(
                matches!(fallo, Err(Fallo::Temporal(_))),
                temporal,
                "{respuesta}"
            );
            assert!(fallo.is_err());
            let quedan = std::fs::read_dir(&base).map_or(0, Iterator::count);
            assert_eq!(quedan, 0, "{respuesta}");
        }
        std::fs::remove_dir_all(base).unwrap();
    }

    #[tokio::test]
    async fn no_pide_nada_a_otros_sitios() {
        let (url, pedidos) = servidor(vec!["HTTP/1.1 200 OK\r\n\r\n"]).await;
        let pedido = Pedido {
            tipo: super::super::Tipo::Material,
            curso: String::new(),
            nombre: String::new(),
            destino: carpeta("otros").join("a.pdf"),
            url,
            temporal: PathBuf::new(),
        };
        let fallo = bajar(&Client::new(), &pedido, &|_, _| {}).await;
        assert!(matches!(fallo, Err(Fallo::Definitivo(_))));
        assert_eq!(pedidos.load(Ordering::SeqCst), 0);
    }
}
