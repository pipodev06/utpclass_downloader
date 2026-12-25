<div align="center">

<p>
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="imagenes/banner-oscuro.svg">
  <img src="imagenes/banner.svg" alt="UTPClass Downloader: descarga los materiales y grabaciones de tus cursos de UTP Class" width="100%">
</picture>
</p>

![Última versión](https://img.shields.io/github/v/release/pipodev06/utpclass_downloader?label=versi%C3%B3n&color=4F7F78&style=flat-square&labelColor=2D3235)
![Rust 2024](https://img.shields.io/badge/Rust-2024-4F7F78?style=flat-square&labelColor=2D3235)
![Tauri 2](https://img.shields.io/badge/Tauri-2-4F7F78?style=flat-square&labelColor=2D3235)

[Descargas](#descargas) · [Funciones](#funciones) · [Cómo funciona](#cómo-funciona) · [Instalación](#instalación) · [Uso](#uso) · [Seguridad](#seguridad)

</div>

![Lista de cursos con sus materiales, grabaciones y estado](imagenes/portada.png)

> [!NOTE]
> Proyecto independiente, sin relación con la Universidad Tecnológica del Perú. Úsalo solo con tu propia cuenta y para tu estudio personal: el material pertenece a sus autores y no debe redistribuirse.

## Descargas

Baja el instalador para Windows 10 u 11 desde la [última versión](https://github.com/pipodev06/utpclass_downloader/releases/latest).

## Funciones

| Cursos                                                                                                                            | Descargas                                                                                                                                                       |
| --------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Lee todos tus cursos**, de todos los ciclos, en pocos segundos · junta los videos de YouTube de cada curso en un `youtube.html` | **Materiales**: PDF, presentaciones, documentos y videos en `periodo / curso / semana`, sin repetir lo que ya tienes · **grabaciones de Zoom**, varias a la vez |
| **Tareas**                                                                                                                        | **Cuenta**                                                                                                                                                      |
| **Tareas y evaluaciones** ordenadas por fecha de entrega, con un enlace a cada una                                                | **Inicio de sesión** en el portal y en Zoom desde la app · opción de recordar la contraseña en el equipo                                                        |

<details>
<summary>Descargas en curso</summary>

![Descargas en curso, con el avance de cada archivo y las que fallaron](imagenes/descargas.png)

</details>

Las capturas usan datos inventados.

## Cómo funciona

<p>
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="imagenes/flujo-oscuro.svg">
  <img src="imagenes/flujo.svg" alt="La interfaz usa el núcleo en Rust, que lee el portal y baja los materiales; las grabaciones de Zoom se bajan con Edge" width="100%">
</picture>
</p>

| Pieza        | Qué hace                                                                                                 |
| ------------ | -------------------------------------------------------------------------------------------------------- |
| **Interfaz** | Muestra cursos, tareas, descargas y configuración.                                                       |
| **Núcleo**   | Lee el portal, ordena los nombres y baja los materiales.                                                 |
| **Edge**     | Inicia sesión con un perfil propio de la app y baja las grabaciones, que Zoom solo entrega en su página. |

## Requisitos

- Windows 10 u 11.
- Microsoft Edge, que ya viene incluido.
- Una cuenta de UTP Class.

## Instalación

1. Descarga y ejecuta el instalador de la [última versión](https://github.com/pipodev06/utpclass_downloader/releases/latest).
2. Windows puede mostrar «Editor desconocido», porque el instalador no tiene un certificado de pago. Haz clic en «Más información» y luego en «Ejecutar de todas formas».

## Uso

1. En **Configuración**, escribe tu usuario y contraseña de la UTP e inicia sesión en el portal y en Zoom.
2. En **Cursos**, haz clic en **Leer cursos**, marca los que quieras y descarga.

## Seguridad

- **Contraseña:** solo se escribe en las páginas de inicio de sesión de la UTP y de Microsoft, con un Edge propio de la app. No pasa por ningún otro servidor.
- **Dónde se guarda:** vive en memoria hasta que cierras la app. Si marcas «Recordar en este equipo», se guarda en el Administrador de credenciales de Windows.
- **Privacidad:** la app no recoge estadísticas. Solo se conecta a la UTP, Zoom, Microsoft y GitHub, donde busca actualizaciones.

> [!WARNING]
> La sesión queda en `%LOCALAPPDATA%\com.pipodev06.utpclassdownloader`, sin cifrar, como en cualquier navegador: no compartas esa carpeta. «Cerrar sesión y borrar datos» la elimina.

## Compilar desde el código

Necesitas [Rust](https://rustup.rs), Node 24 con pnpm y los [requisitos de Tauri](https://tauri.app/start/prerequisites/).

```powershell
pnpm install
pnpm tauri dev
```

Pruebas y revisión: `pnpm lint`, `pnpm typecheck` y, en `src-tauri/`, `cargo clippy --all-targets` y `cargo test`. Más detalles en [CLAUDE.md](CLAUDE.md).

## Estructura

```text
src/
├── compartido/          # piezas comunes de la interfaz
├── estilos/             # tokens y estilos globales
└── funcionalidades/     # cursos, tareas, descargas y configuración
src-tauri/src/
├── nucleo/              # lógica pura: nombres, materiales, tareas y grabaciones
├── descargas/           # archivos y grabaciones de Zoom
├── portal.rs            # lectura de UTP Class
├── navegador.rs         # control de Edge
└── actualizacion.rs     # búsqueda de versiones nuevas
herramientas/            # publicar.mjs: firma y publica el instalador que genera GitHub
```

## Tecnologías

| Pieza                          | Para qué                                 |
| ------------------------------ | ---------------------------------------- |
| Tauri 2 · Rust                 | Aplicación de escritorio y descargas     |
| React 19 · TypeScript · Vite 8 | Interfaz                                 |
| reqwest · tokio                | Red y tareas en paralelo                 |
| keyring                        | Administrador de credenciales de Windows |

## Limitaciones

- Solo funciona en Windows.
- El instalador no tiene firma digital de Windows.

## Licencia

[MIT](LICENSE)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="imagenes/pie-oscuro.svg">
  <img src="imagenes/pie.svg" alt="Hecho por pipodev" width="100%">
</picture>
