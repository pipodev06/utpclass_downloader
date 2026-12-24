import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import { textoError } from "../../compartido/formato";
import {
  type Curso,
  leerCursos,
  type Lectura,
  type Listado,
  verCursos,
} from "../../compartido/ordenes";

export interface Fila {
  id: string;
  nombre: string;
  periodo: string;
  /** Falta mientras el curso se lee por primera vez. */
  datos?: Curso;
  leyendo: boolean;
}

interface Progreso {
  filas: Fila[];
  leidos: number;
}

/** Último listado de cursos y la lectura en curso. */
export function usarCursos(alTerminar: () => void) {
  const [listado, setListado] = useState<Listado | null>();
  const [progreso, setProgreso] = useState<Progreso>();
  const [leyendo, setLeyendo] = useState(false);
  const [error, setError] = useState<string>();

  const refrescar = useCallback(async () => {
    try {
      setListado(await verCursos());
    } catch (e) {
      toast.error(textoError(e));
    }
  }, []);

  useEffect(() => {
    void refrescar();
    const escucha = listen<Lectura>("lectura", ({ payload }) => {
      setProgreso((previo) => {
        if (payload.paso === "cursos") {
          const filas = payload.cursos.map(([id, nombre, periodo]) => ({
            id,
            nombre,
            periodo,
            leyendo: true,
          }));
          return { filas, leidos: 0 };
        }
        if (!previo) return previo;
        const { curso } = payload;
        return {
          filas: previo.filas.map((f) =>
            f.id === curso.id ? { ...f, datos: curso, leyendo: false } : f,
          ),
          leidos: previo.leidos + 1,
        };
      });
    });
    return () => void escucha.then((dejar) => dejar());
  }, [refrescar]);

  async function leer() {
    setLeyendo(true);
    setError(undefined);
    try {
      setListado(await leerCursos());
    } catch (e) {
      setError(textoError(e));
    } finally {
      setLeyendo(false);
      setProgreso(undefined);
      alTerminar();
    }
  }

  const filas: Fila[] =
    progreso?.filas ??
    listado?.cursos.map((datos) => ({
      id: datos.id,
      nombre: datos.nombre,
      periodo: datos.periodo,
      datos,
      leyendo,
    })) ??
    [];
  return { listado, filas, progreso, leyendo, error, leer, refrescar };
}

export type EstadoCursos = ReturnType<typeof usarCursos>;
