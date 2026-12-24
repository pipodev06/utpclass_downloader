// Compila y firma el instalador, y prepara los archivos de un release: el instalador, con un
// nombre sin espacios, y latest.json. No publica nada: deja todo en src-tauri/target/publicar.
import { spawnSync } from "node:child_process";
import { copyFile, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
import { pedirClave } from "./clave.mjs";

const REPO = "https://github.com/pipodev06/utpclass_downloader";
const raiz = join(import.meta.dirname, "..", "src-tauri");
const { productName, version } = JSON.parse(await readFile(join(raiz, "tauri.conf.json"), "utf8"));

const llave = join(homedir(), ".tauri", "utpclass_downloader.key");
const clave = await pedirClave(llave);
if (clave === null) {
  console.error(`No se pudo firmar con ${llave}: revisa la contraseña.`);
  process.exit(1);
}

const compilacion = spawnSync("pnpm tauri build", {
  cwd: join(raiz, ".."),
  shell: true,
  stdio: "inherit",
  env: {
    ...process.env,
    TAURI_SIGNING_PRIVATE_KEY: llave,
    TAURI_SIGNING_PRIVATE_KEY_PASSWORD: clave,
    // Sin esto, el ejecutable lleva las rutas del equipo, con el nombre de usuario.
    CARGO_ENCODED_RUSTFLAGS: [
      `--remap-path-prefix=${homedir()}=~`,
      `--remap-path-prefix=${raiz}=app`,
    ].join("\x1f"),
  },
});
if (compilacion.status !== 0) process.exit(1);

const instalador = join(
  raiz,
  "target/release/bundle/nsis",
  `${productName}_${version}_x64-setup.exe`,
);
const signature = (await readFile(`${instalador}.sig`, "utf8")).trim();
const nombre = `UTPClass-Downloader-Setup-${version}.exe`;
const url = `${REPO}/releases/download/v${version}/${nombre}`;

const salida = join(raiz, "target/publicar");
await rm(salida, { recursive: true, force: true });
await mkdir(salida, { recursive: true });
await copyFile(instalador, join(salida, nombre));
await writeFile(
  join(salida, "latest.json"),
  JSON.stringify(
    {
      version,
      pub_date: new Date().toISOString(),
      platforms: { "windows-x86_64": { signature, url } },
    },
    null,
    2,
  ),
);
console.log(`Listo en ${salida}`);
