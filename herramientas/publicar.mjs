// Prepara los archivos de un release: el instalador, con un nombre sin espacios, y latest.json.
// Se corre después de `pnpm tauri build`. No publica nada: deja todo en src-tauri/target/publicar.
import { copyFile, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";

const REPO = "https://github.com/pipodev06/utpclass_downloader";
const raiz = join(import.meta.dirname, "..", "src-tauri");
const { productName, version } = JSON.parse(await readFile(join(raiz, "tauri.conf.json"), "utf8"));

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
