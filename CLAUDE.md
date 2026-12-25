# UTPClass Downloader

App de escritorio (Tauri 2, Rust + React con TypeScript) que baja materiales y grabaciones de UTP Class. Windows 10/11.

## Comandos

- `pnpm tauri dev`: abrir la app en desarrollo.
- `pnpm typecheck`, `pnpm lint`; en `src-tauri/`: `cargo clippy --all-targets`, `cargo test`.
- `cargo test -- --ignored` (en `src-tauri/`): compara los nombres con la caché de la v2.0.1 instalada en este equipo.
- `cargo test --test portal -- --ignored`: abre Edge oculto contra un portal, un Zoom y un Microsoft simulados.
- `cargo run --example descargar -- <carpeta de datos> <carpeta de prueba> [grabaciones]`: baja de verdad tres materiales y una grabación; usar una carpeta temporal.
- `cargo run --example listar -- <carpeta de datos>`: prueba real de la API con la sesión que dejó guardada la app; solo muestra cantidades.
- `node herramientas/publicar.mjs X.Y.Z [novedades]`: descarga el instalador que generó GitHub con la etiqueta `vX.Y.Z`, comprueba su origen, lo firma con la llave de este equipo y, tras confirmar, publica la versión. La contraseña la escribe el usuario en su terminal.
- `node herramientas/cambiar-clave.mjs`: pone o cambia la contraseña de la llave de firma sin cambiar la llave. Lo ejecuta el usuario en su terminal.

## Decisiones

- La clave de firma está fuera del repo, en `~/.tauri/utpclass_downloader.key`. Si se pierde o cambia, las apps instaladas no podrán actualizarse. La app busca `latest.json` en el último release.
- El correo de los commits es el `noreply` de GitHub: el repo es público.
- `src-tauri/src/nucleo/` es lógica pura, sin red ni interfaz.
- Los nombres en disco deben salir idénticos a los de la v2.0.1 (Python); si cambian, se vuelve a bajar todo. No tocar `nombres.rs` sin correr la prueba ignorada.
- `listado.json` conserva el formato de la v2.0.1 para tomar su caché como listado anterior y heredar los nombres.
- El nombre visible es «UTPClass Downloader» a propósito: con «UTP Class Downloader», el instalador usaría la carpeta de datos de la v2.0.1.
- El repositorio es público: nada de datos de cursos, sesión ni credenciales, tampoco en las pruebas.
- Usuario y contraseña se escriben en la app, que los pone en el login de la UTP y en el de Microsoft (Zoom) solo si el origen es exacto. Se envían una vez por intento: repetir una contraseña mala bloquea la cuenta.
- Edge se abre con un perfil propio (`sesion/navegador`). Tras `Browser.close` su proceso sigue vivo más de un minuto: se espera a que suelte el candado del perfil y se termina.
- La contraseña vive en memoria; con «Recordar en este equipo» va al Administrador de credenciales de Windows (`recuerdo.rs`). Nunca se devuelve a la interfaz ni se escribe en `ajustes.json`.
- Zoom solo entrega el archivo al botón de su página: las grabaciones se bajan con Edge oculto. Las descargas empiezan de a una porque el aviso de Edge no dice de qué pestaña viene; una vez iniciadas, corren en paralelo.
- La carpeta temporal que recibe Edge debe ser absoluta y con `\`: si mezcla `/`, cancela la descarga sin decir por qué.
- Los materiales se bajan directo de S3, sin la sesión. Solo se aceptan sitios de `HOSTS_ARCHIVOS`, también en las redirecciones.
- Interfaz: tokens del skill `diseno-apps`, estilo neutro, en `src/estilos/`.
- Datos de la app en `%LOCALAPPDATA%\com.pipodev06.utpclassdownloader`; los de la v2.0.1 solo se leen.
