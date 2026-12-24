import { useEffect, useState } from "react";
import { toast } from "sonner";
import { textoError } from "./formato";
import { buscarActualizacion, instalarActualizacion } from "./ordenes";

/** Busca una versión nueva al abrir la app, sin molestar si no hay conexión. */
export function usarActualizacion() {
  const [nueva, setNueva] = useState<string | null>(null);
  const [ocupada, setOcupada] = useState(false);

  useEffect(() => {
    buscarActualizacion()
      .then(setNueva)
      .catch(() => undefined);
  }, []);

  async function hacer(accion: () => Promise<void>) {
    setOcupada(true);
    try {
      await accion();
    } catch (e) {
      toast.error(textoError(e));
    } finally {
      setOcupada(false);
    }
  }

  return {
    nueva,
    ocupada,
    buscar: () =>
      hacer(async () => {
        const version = await buscarActualizacion();
        setNueva(version);
        toast(version ? `Hay una versión nueva: ${version}` : "Ya tienes la última versión");
      }),
    instalar: () => hacer(instalarActualizacion),
  };
}

export type Actualizacion = ReturnType<typeof usarActualizacion>;
