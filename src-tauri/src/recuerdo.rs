//! Usuario y contraseña en el Administrador de credenciales de Windows, solo si se pide.

use keyring::v1::{Entry, Error};

use crate::sesion::Credenciales;

const SERVICIO: &str = "UTPClass Downloader";
/// Va antes de la contraseña; un usuario no puede contener un salto de línea.
const SEPARADOR: char = '\n';

fn entrada() -> Result<Entry, Error> {
    Entry::new(SERVICIO, "cuenta-utp")
}

pub fn leer() -> Option<Credenciales> {
    let guardado = entrada().ok()?.get_password().ok()?;
    let (usuario, contrasena) = guardado.split_once(SEPARADOR)?;
    Credenciales::nuevas(usuario, contrasena)
}

pub fn guardar(credenciales: &Credenciales) -> Result<(), Error> {
    entrada()?.set_password(&format!(
        "{}{SEPARADOR}{}",
        credenciales.usuario(),
        credenciales.contrasena()
    ))
}

pub fn borrar() -> Result<(), Error> {
    match entrada()?.delete_credential() {
        Err(Error::NoEntry) => Ok(()),
        otro => otro,
    }
}
