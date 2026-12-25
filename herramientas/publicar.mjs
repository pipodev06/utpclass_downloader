// Firma el instalador que generó GitHub Actions y lo publica como versión en GitHub.
//
// Uso: node herramientas/publicar.mjs 1.2.0 [archivo con las novedades]
//
// Antes hay que subir la etiqueta v1.2.0 y esperar a que termine el flujo «Instalador». Solo firma si
// GitHub certifica que el archivo salió de ese flujo y de esa etiqueta. Necesita `gh` con la sesión
// iniciada. La llave privada se lee de ~/.tauri/utpclass_downloader.key y nunca sale de este equipo.
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { homedir, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline/promises";
import { pedirClave } from "./clave.mjs";
import { esFirmaValida } from "./firma.mjs";

const REPO = "pipodev06/utpclass_downloader";
const LLAVE = join(homedir(), ".tauri", "utpclass_downloader.key");
const raiz = join(import.meta.dirname, "..");

class Fallo extends Error {}

function gh(...argumentos) {
  const { status } = spawnSync("gh", argumentos, { stdio: "inherit" });
  return status === 0;
}

/** Número del último flujo «Instalador» que terminó bien con esa etiqueta. */
function buscarFlujo(etiqueta) {
  const { status, stdout } = spawnSync(
    "gh",
    [
      ...["run", "list", "--repo", REPO, "--workflow", "instalador.yml", "--branch", etiqueta],
      ...["--status", "success", "--limit", "1", "--json", "databaseId"],
    ],
    { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] },
  );
  if (status !== 0) throw new Fallo("No se pudo consultar GitHub: revisa `gh auth status`.");
  const [flujo] = JSON.parse(stdout);
  if (!flujo) throw new Fallo(`No hay un instalador terminado para ${etiqueta}.`);
  return String(flujo.databaseId);
}

/** Firma el archivo y devuelve la firma. */
async function firmar(archivo, version, clave) {
  const { TAURI_SIGNING_PRIVATE_KEY: _, ...entorno } = process.env;
  const { status } = spawnSync(`pnpm tauri signer sign --app-version ${version} "${archivo}"`, {
    cwd: raiz,
    shell: true,
    stdio: ["ignore", "ignore", "inherit"],
    env: {
      ...entorno,
      TAURI_SIGNING_PRIVATE_KEY_PATH: LLAVE,
      TAURI_SIGNING_PRIVATE_KEY_PASSWORD: clave,
    },
  });
  if (status !== 0) throw new Fallo("No se pudo firmar el instalador.");
  return (await readFile(`${archivo}.sig`, "utf8")).trim();
}

async function publicar(version, novedades, carpeta) {
  const etiqueta = `v${version}`;
  const flujo = buscarFlujo(etiqueta);
  if (!gh("run", "download", flujo, "--repo", REPO, "--name", "instalador", "--dir", carpeta)) {
    throw new Fallo("No se pudo descargar el instalador.");
  }
  const nombre = `UTPClass-Downloader-Setup-${version}.exe`;
  const instalador = join(carpeta, nombre);
  const certificado = gh(
    ...["attestation", "verify", instalador, "--repo", REPO],
    ...["--signer-workflow", `${REPO}/.github/workflows/instalador.yml`],
    ...["--source-ref", `refs/tags/${etiqueta}`, "--deny-self-hosted-runners"],
  );
  if (!certificado) {
    throw new Fallo("GitHub no certifica el origen del instalador: no se firmó.");
  }

  const clave = await pedirClave(LLAVE);
  if (clave === null) throw new Fallo(`No se pudo firmar con ${LLAVE}: revisa la contraseña.`);
  const signature = await firmar(instalador, version, clave);
  const configuracion = join(raiz, "src-tauri", "tauri.conf.json");
  const { pubkey } = JSON.parse(await readFile(configuracion, "utf8")).plugins.updater;
  if (!esFirmaValida(await readFile(instalador), signature, pubkey, version)) {
    throw new Fallo("La firma no corresponde a la llave de la app: las instaladas la rechazarían.");
  }

  const url = `https://github.com/${REPO}/releases/download/${etiqueta}/${nombre}`;
  const aviso = join(carpeta, "latest.json");
  const platforms = { "windows-x86_64": { signature, url } };
  const contenido = { version, pub_date: new Date().toISOString(), platforms };
  await writeFile(aviso, JSON.stringify(contenido, null, 2));

  const terminal = createInterface({ input: process.stdin, output: process.stdout });
  const respuesta = await terminal.question(
    `Se publicará ${nombre} en ${REPO}, a la vista de todos. ¿Seguir? (s/n) `,
  );
  terminal.close();
  if (respuesta.trim().toLowerCase() !== "s") throw new Fallo("No se publicó nada.");
  const notas = novedades ? ["--notes-file", novedades] : ["--notes", `Versión ${version}`];
  const creada = gh(
    ...["release", "create", etiqueta, instalador, aviso, "--repo", REPO, "--verify-tag"],
    ...["--title", `UTPClass Downloader ${version}`, ...notas],
  );
  if (!creada) throw new Fallo("No se pudo crear la versión en GitHub.");
}

const [version = "", archivo] = process.argv.slice(2);
const novedades = archivo && resolve(archivo);
if (!/^\d+\.\d+\.\d+$/.test(version)) {
  console.error("Uso: node herramientas/publicar.mjs X.Y.Z [archivo con las novedades]");
  process.exit(1);
}
const faltante = [LLAVE, novedades].find((ruta) => ruta && !existsSync(ruta));
if (faltante) {
  console.error(`No existe ${faltante}`);
  process.exit(1);
}
const carpeta = await mkdtemp(join(tmpdir(), "publicar-"));
try {
  await publicar(version, novedades, carpeta);
} catch (error) {
  if (!(error instanceof Fallo)) throw error;
  console.error(error.message);
  process.exitCode = 1;
} finally {
  await rm(carpeta, { recursive: true, force: true });
}
