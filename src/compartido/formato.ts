const fecha = new Intl.DateTimeFormat("es-PE", {
  day: "2-digit",
  month: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
  hourCycle: "h23",
});

/** `24/12 23:50` */
export const fechaCorta = (ms: number) => fecha.format(ms).replace(",", "");

export const textoError = (error: unknown) =>
  typeof error === "string" ? error : "Algo falló. Vuelve a intentarlo";
