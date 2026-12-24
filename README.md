<img src="src-tauri/icono.svg" width="72" alt="">

# UTPClass Downloader

App de escritorio para Windows que baja los materiales y las grabaciones de Zoom de tus cursos de UTP Class, sin entrar curso por curso. También reúne tus tareas y evaluaciones.

> Proyecto independiente, sin relación con la Universidad Tecnológica del Perú. Úsalo solo con tu propia cuenta y para tu estudio personal: el material pertenece a sus autores y no debe redistribuirse.

![Lista de cursos](docs/cursos.png)

![Descargas en curso](docs/descargas.png)

Las capturas usan datos inventados.

## Qué hace

- Lee todos tus cursos, de todos los ciclos, en pocos segundos.
- Baja PDF, presentaciones, documentos y videos a `periodo / curso / semana`, y salta lo que ya tienes.
- Baja las grabaciones de Zoom, varias a la vez.
- Junta los videos de YouTube de cada curso en un `youtube.html`.
- Ordena las tareas por fecha de entrega, con un enlace a cada una.

## Instalar

1. Descarga el instalador desde [Releases](https://github.com/pipodev06/utpclass_downloader/releases/latest).
2. Windows puede mostrar «Editor desconocido», porque el instalador no tiene un certificado de pago. Haz clic en «Más información» y luego en «Ejecutar de todas formas».
3. En **Configuración**, escribe tu usuario y contraseña de la UTP e inicia sesión en el portal y en Zoom.
4. En **Cursos**, haz clic en **Leer cursos**, marca los que quieras y descarga.

Requiere Windows 10 u 11 con Microsoft Edge, que ya viene incluido.

## Tu cuenta

- La contraseña solo se escribe en las páginas de inicio de sesión de la UTP y de Microsoft, con un Edge propio de la app. No pasa por ningún otro servidor.
- Vive en memoria hasta que cierras la app. Si marcas «Recordar en este equipo», se guarda en el Administrador de credenciales de Windows.
- La sesión queda en `%LOCALAPPDATA%\com.pipodev06.utpclassdownloader`, sin cifrar, como en cualquier navegador: no compartas esa carpeta. «Cerrar sesión y borrar datos» la elimina.
- La app no recoge estadísticas. Solo se conecta a la UTP, Zoom, Microsoft y GitHub, donde busca actualizaciones.

## Desarrollo

Necesitas [Rust](https://rustup.rs), Node 24 con pnpm y los [requisitos de Tauri](https://tauri.app/start/prerequisites/).

```
pnpm install
pnpm tauri dev
```

Pruebas y revisión: `pnpm lint`, `pnpm typecheck` y, en `src-tauri/`, `cargo clippy --all-targets` y `cargo test`. Más detalles en [CLAUDE.md](CLAUDE.md).

## Licencia

[MIT](LICENSE)
