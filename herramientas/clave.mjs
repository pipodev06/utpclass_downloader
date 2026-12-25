// Contraseña de la llave de firma: se pide en la terminal y se comprueba antes de firmar el instalador.
import { spawnSync } from "node:child_process";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

const raiz = join(import.meta.dirname, "..");

/** Pide un texto y muestra un asterisco por letra. Ctrl+C sale. */
export function pedirOculto(pregunta) {
  const { stdin, stdout } = process;
  stdout.write(pregunta);
  stdin.setRawMode(true);
  stdin.setEncoding("utf8");
  stdin.resume();
  return new Promise((listo) => {
    let letras = [];
    const terminar = () => {
      stdin.off("data", leer);
      stdin.setRawMode(false);
      stdin.pause();
      stdout.write("\n");
    };
    const leer = (texto) => {
      // Las flechas y otras teclas especiales llegan como una secuencia que empieza con Escape.
      if (texto.startsWith("\x1b")) return;
      for (const letra of texto) {
        if (letra === "\r" || letra === "\n") {
          terminar();
          listo(letras.join(""));
          return;
        }
        if (letra === "\x03") {
          terminar();
          process.exit(130);
        }
        if (letra === "\b" || letra === "\x7f") {
          if (letras.pop() !== undefined) stdout.write("\b \b");
        } else if (letra >= " ") {
          letras.push(letra);
          stdout.write("*");
        }
      }
    };
    stdin.on("data", leer);
  });
}

/** Por qué no se puede usar Tauri para firmar, o `null` si funciona. Evita culpar a la contraseña. */
export function fallaDeTauri() {
  const { status, stdout, stderr } = spawnSync("pnpm tauri --version", {
    cwd: raiz,
    shell: true,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  });
  if (status === 0) return null;
  return `No se pudo ejecutar \`pnpm tauri\`, que hace la firma:
${`${stdout}${stderr}`.trim()}
Si dice «punto de montaje no confiable», cierra Krust y ábrelo desde el menú Inicio.`;
}

/** Firma el archivo y devuelve la firma, o `null` si no se pudo. */
export async function firmar(archivo, version, llave, clave) {
  const { TAURI_SIGNING_PRIVATE_KEY: _, ...entorno } = process.env;
  const { status } = spawnSync(`pnpm tauri signer sign --app-version ${version} "${archivo}"`, {
    cwd: raiz,
    shell: true,
    stdio: "ignore",
    env: {
      ...entorno,
      TAURI_SIGNING_PRIVATE_KEY_PATH: llave,
      TAURI_SIGNING_PRIVATE_KEY_PASSWORD: clave,
    },
  });
  return status === 0 ? (await readFile(`${archivo}.sig`, "utf8")).trim() : null;
}

/** Firma un archivo de prueba: así un error al escribirla se corrige en el momento. */
async function abreLaLlave(llave, clave) {
  const carpeta = await mkdtemp(join(tmpdir(), "firma-"));
  try {
    const archivo = join(carpeta, "prueba.txt");
    await writeFile(archivo, "prueba");
    return (await firmar(archivo, "0.0.0", llave, clave)) !== null;
  } finally {
    await rm(carpeta, { recursive: true, force: true });
  }
}

/** La contraseña de `llave`, o `null` tras tres intentos fallidos. */
export async function pedirClave(llave) {
  const guardada = process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD;
  if (guardada !== undefined || !process.stdin.isTTY) {
    const clave = guardada ?? "";
    return (await abreLaLlave(llave, clave)) ? clave : null;
  }
  for (let intento = 0; intento < 3; intento++) {
    const clave = await pedirOculto("Contraseña de la llave (Intro si no tiene): ");
    if (await abreLaLlave(llave, clave)) return clave;
    console.error("No se pudo firmar con esa contraseña.");
  }
  return null;
}
