// Comprobación de las firmas de Tauri (minisign), igual que la hace la app antes de actualizarse.
import { createHash, createPublicKey, verify } from "node:crypto";

const deBase64 = (texto) => Buffer.from(texto, "base64");

/**
 * `firma` (el contenido del `.sig`) es de `datos`, la hizo la llave de `publica` y es de esa versión.
 * `publica` es la `pubkey` de tauri.conf.json.
 */
export function esFirmaValida(datos, firma, publica, version) {
  const llave = deBase64(deBase64(publica).toString("utf8").trim().split("\n")[1]);
  const lineas = deBase64(firma).toString("utf8").split(/\r?\n/);
  const cuerpo = deBase64(lineas[1] ?? "");
  const comentario = (lineas[2] ?? "").replace("trusted comment: ", "");
  const global = deBase64(lineas[3] ?? "");
  // Cada una empieza con 2 bytes de algoritmo y 8 del número de llave.
  if (cuerpo.length !== 74 || cuerpo.toString("latin1", 0, 2) !== "ED") return false;
  if (!cuerpo.subarray(2, 10).equals(llave.subarray(2, 10))) return false;
  if (!comentario.split("\t").includes(`version:${version}`)) return false;

  const cabecera = Buffer.from("302a300506032b6570032100", "hex");
  const clave = createPublicKey({
    key: Buffer.concat([cabecera, llave.subarray(10)]),
    format: "der",
    type: "spki",
  });
  const sello = cuerpo.subarray(10);
  const resumen = createHash("blake2b512").update(datos).digest();
  return (
    verify(null, resumen, clave, sello) &&
    verify(null, Buffer.concat([sello, Buffer.from(comentario)]), clave, global)
  );
}
