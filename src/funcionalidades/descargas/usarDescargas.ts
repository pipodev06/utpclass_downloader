import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { textoError } from "../../compartido/formato";
import { type Trabajo, verDescargas } from "../../compartido/ordenes";

const porId = (trabajos: Trabajo[]) => new Map(trabajos.map((t) => [t.id, t]));

/** La cola de descargas, al día con los avisos de la app. */
export function usarDescargas() {
  const [trabajos, setTrabajos] = useState<ReadonlyMap<number, Trabajo>>(new Map());

  useEffect(() => {
    // Primero se escucha y luego se pide la lista: así no se pierde ningún cambio.
    const escucha = listen<Trabajo[]>("descargas", ({ payload }) =>
      setTrabajos((previos) => new Map([...previos, ...porId(payload)])),
    );
    escucha
      .then(verDescargas)
      .then((lista) => setTrabajos(porId(lista)))
      .catch((e: unknown) => toast.error(textoError(e)));
    return () => void escucha.then((dejar) => dejar());
  }, []);

  return { trabajos: [...trabajos.values()], reemplazar: (l: Trabajo[]) => setTrabajos(porId(l)) };
}

export const estaActivo = (t: Trabajo) => t.estado === "enCola" || t.estado === "enCurso";
