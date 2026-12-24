# UTPClass Downloader

App de escritorio (Tauri 2, Rust + React con TypeScript) que baja materiales y grabaciones de UTP Class. Windows 10/11.

## Comandos

- `pnpm tauri dev`: abrir la app en desarrollo.
- `pnpm typecheck`, `pnpm lint`; en `src-tauri/`: `cargo clippy --all-targets`, `cargo test`.
- `cargo test -- --ignored` (en `src-tauri/`): compara los nombres con la caché de la v2.0.1 instalada en este equipo.
- `cargo test --test portal -- --ignored`: abre Edge oculto contra un portal simulado local.
- `cargo run --example listar -- <carpeta de datos>`: prueba real del login y la API; solo muestra cantidades.

## Decisiones

- `src-tauri/src/nucleo/` es lógica pura, sin red ni interfaz.
- Los nombres en disco deben salir idénticos a los de la v2.0.1 (Python); si cambian, se vuelve a bajar todo. No tocar `nombres.rs` sin correr la prueba ignorada.
- `listado.json` conserva el formato de la v2.0.1 para tomar su caché como listado anterior y heredar los nombres.
- El nombre visible es «UTPClass Downloader» a propósito: con «UTP Class Downloader», el instalador usaría la carpeta de datos de la v2.0.1.
- El repositorio será público: nada de datos de cursos, sesión ni credenciales, tampoco en las pruebas.
- La contraseña se escribe solo en la ventana de Edge; la app no la lee ni la guarda.
- Edge se abre con un perfil propio (`sesion/navegador`). Tras `Browser.close` su proceso sigue vivo más de un minuto: se espera a que suelte el candado del perfil y se termina.
