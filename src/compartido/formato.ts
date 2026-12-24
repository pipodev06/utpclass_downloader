const fecha = new Intl.DateTimeFormat("es-PE", {
  day: "2-digit",
  month: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
  hourCycle: "h23",
});
const entero = new Intl.NumberFormat("es-PE", { maximumFractionDigits: 0 });
const decimal = new Intl.NumberFormat("es-PE", {
  minimumFractionDigits: 1,
  maximumFractionDigits: 1,
});

/** `24/12 23:50`. Acepta milisegundos o una fecha sin zona, como las del portal. */
export const fechaCorta = (cuando: number | string) =>
  // En es-PE, el día y el mes salen sin el cero inicial.
  fecha
    .format(new Date(cuando))
    .replace(",", "")
    .replace(/\b\d\b/g, "0$&");

/** Agrega el año si no es el actual: `24/12/2025 23:50`. */
export function fechaConAnio(cuando: string) {
  const anio = new Date(cuando).getFullYear();
  const texto = fechaCorta(cuando);
  return anio === new Date().getFullYear() ? texto : texto.replace(" ", `/${anio} `);
}

export const numero = (n: number) => entero.format(n);

/** `3.1 MB` */
export function peso(bytes: number) {
  if (bytes >= 1e9) return `${decimal.format(bytes / 1e9)} GB`;
  if (bytes >= 1e6) return `${decimal.format(bytes / 1e6)} MB`;
  return `${entero.format(bytes / 1e3)} KB`;
}

/** Para buscar sin que importen tildes ni mayúsculas. */
export const simple = (texto: string) =>
  texto.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

export const textoError = (error: unknown) =>
  typeof error === "string" ? error : "Algo falló. Vuelve a intentarlo";
