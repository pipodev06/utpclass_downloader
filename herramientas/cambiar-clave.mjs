// Pone o cambia la contraseña de la llave de firma, sin cambiar la llave: las apps instaladas siguen
// aceptando las actualizaciones.
//
// Uso: node herramientas/cambiar-clave.mjs
//
// La llave anterior queda al lado, terminada en `.respaldo`. Nada se reemplaza si la nueva no firma.
import { createPrivateKey, createPublicKey, randomBytes, scryptSync } from "node:crypto";
import { constants, existsSync } from "node:fs";
import { copyFile, mkdtemp, readFile, rename, rm, writeFile } from "node:fs/promises";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { fallaDeTauri, firmar, pedirOculto } from "./clave.mjs";
import { esFirmaValida } from "./firma.mjs";

const LLAVE = join(homedir(), ".tauri", "utpclass_downloader.key");
const RESPALDO = `${LLAVE}.respaldo`;
const LARGO_MINIMO = 12;
// Una llave de minisign: algoritmos (6 bytes), sal (32), límites de scrypt (8 y 8) y lo cifrado (104):
// número de llave (8), llave Ed25519 (semilla y pública, 32 y 32) y suma de comprobación (32).
const SAL = 6;
const LIMITES = 38;
const CIFRADO = 54;
const LARGO = 158;

class Fallo extends Error {}

/** Cifra o descifra: es la misma operación. */
function aplicar(clave, sal, datos) {
  // Lo que resulta de los límites que usan minisign y Tauri.
  const opciones = { N: 32768, r: 8, p: 1, maxmem: 128 * 1024 * 1024 };
  const mascara = scryptSync(clave, sal, datos.length, opciones);
  return Buffer.from(datos.map((byte, i) => byte ^ mascara[i]));
}

/** Lo descifrado es la pareja de la llave pública de la app. */
function esLaLlave(claro, publica) {
  const semilla = claro.subarray(8, 40);
  const cabecera = Buffer.from("302e020100300506032b657004220420", "hex");
  const privada = createPrivateKey({
    key: Buffer.concat([cabecera, semilla]),
    format: "der",
    type: "pkcs8",
  });
  const derivada = createPublicKey(privada).export({ format: "der", type: "spki" }).subarray(12);
  return (
    derivada.equals(claro.subarray(40, 72)) &&
    derivada.equals(publica.subarray(10)) &&
    claro.subarray(0, 8).equals(publica.subarray(2, 10))
  );
}

async function cambiar() {
  if (!process.stdin.isTTY) throw new Fallo("Ejecútalo en una terminal: pide la contraseña.");
  if (existsSync(RESPALDO)) throw new Fallo(`Ya existe ${RESPALDO}: guárdalo en otro lugar.`);
  const falla = fallaDeTauri();
  if (falla) throw new Fallo(falla);
  const configuracion = join(import.meta.dirname, "..", "src-tauri", "tauri.conf.json");
  const { pubkey } = JSON.parse(await readFile(configuracion, "utf8")).plugins.updater;
  const publica = Buffer.from(
    Buffer.from(pubkey, "base64").toString("utf8").trim().split("\n")[1],
    "base64",
  );

  const texto = Buffer.from(await readFile(LLAVE, "utf8"), "base64").toString("utf8");
  const [comentario, codificada = ""] = texto.split(/\r?\n/);
  const llave = Buffer.from(codificada, "base64");
  const limites = Buffer.alloc(16);
  limites.writeBigUInt64LE(1_048_576n, 0);
  limites.writeBigUInt64LE(33_554_432n, 8);
  const conocida =
    llave.length === LARGO &&
    llave.toString("latin1", 0, SAL) === "EdScB2" &&
    llave.subarray(LIMITES, CIFRADO).equals(limites);
  if (!conocida) throw new Fallo("El formato de la llave no es el esperado: no se cambió nada.");

  const abrir = (clave) => {
    const claro = aplicar(clave, llave.subarray(SAL, LIMITES), llave.subarray(CIFRADO));
    return esLaLlave(claro, publica) ? claro : null;
  };
  let claro = abrir("");
  if (claro) console.log("La llave no tiene contraseña.");
  else claro = abrir(await pedirOculto("Contraseña actual: "));
  if (!claro) throw new Fallo("Esa contraseña no abre la llave de la app: no se cambió nada.");

  const nueva = await pedirOculto(`Contraseña nueva (mínimo ${LARGO_MINIMO} caracteres): `);
  if (nueva.length < LARGO_MINIMO) throw new Fallo("Es muy corta: no se cambió nada.");
  if ((await pedirOculto("Repítela: ")) !== nueva) {
    throw new Fallo("No coinciden: no se cambió nada.");
  }

  const sal = randomBytes(LIMITES - SAL);
  const cifrada = Buffer.concat([
    llave.subarray(0, SAL),
    sal,
    limites,
    aplicar(nueva, sal, claro),
  ]).toString("base64");
  // Al lado de la llave, para que reemplazarla sea un solo paso.
  const carpeta = await mkdtemp(join(dirname(LLAVE), "clave-"));
  try {
    const candidata = join(carpeta, "nueva.key");
    const contenido = Buffer.from(`${comentario}\n${cifrada}\n`).toString("base64");
    await writeFile(candidata, contenido, { mode: 0o600 });
    const prueba = join(carpeta, "prueba.txt");
    await writeFile(prueba, "prueba");
    const firma = await firmar(prueba, "0.0.0", candidata, nueva);
    if (firma === null || !esFirmaValida(Buffer.from("prueba"), firma, pubkey, "0.0.0")) {
      throw new Fallo("La llave nueva no firma bien: no se cambió nada.");
    }
    await copyFile(LLAVE, RESPALDO, constants.COPYFILE_EXCL);
    await rename(candidata, LLAVE);
  } finally {
    await rm(carpeta, { recursive: true, force: true });
  }
  console.log(`Listo: la llave es la misma y ahora pide la contraseña nueva.
La anterior quedó en ${RESPALDO}. Guarda una copia de la nueva y su contraseña fuera de este equipo;
después borra el respaldo, porque se abre con la contraseña de antes.`);
}

try {
  await cambiar();
} catch (error) {
  if (!(error instanceof Fallo)) throw error;
  console.error(error.message);
  process.exitCode = 1;
}
