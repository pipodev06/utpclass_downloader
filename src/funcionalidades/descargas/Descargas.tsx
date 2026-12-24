import { FolderOpen, Square } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { Barra } from "../../compartido/Barra";
import { Estado } from "../../compartido/Estado";
import { numero, peso, textoError } from "../../compartido/formato";
import {
  abrirCarpeta,
  detenerDescargas,
  type EstadoTrabajo,
  limpiarDescargas,
  reintentarDescargas,
  type Trabajo,
} from "../../compartido/ordenes";
import { estaActivo } from "./usarDescargas";

/** En el orden en que se muestran. */
const ESTADOS: [EstadoTrabajo, string][] = [
  ["enCurso", "En curso"],
  ["fallida", "Fallidas"],
  ["enCola", "En cola"],
  ["detenida", "Detenidas"],
  ["lista", "Listas"],
  ["noDisponible", "No disponibles"],
];
const ORDEN = new Map(ESTADOS.map(([estado], i) => [estado, i]));
const POR_PAGINA = 100;

function Avance({ trabajo }: { trabajo: Trabajo }) {
  const { estado, recibidos, total, velocidad, mensaje, nombre } = trabajo;
  switch (estado) {
    case "enCurso":
      if (recibidos === 0) return <Estado tipo="cargando">Preparando</Estado>;
      return (
        <div className="bajada">
          <Barra etiqueta={nombre} valor={total ? recibidos / total : undefined} />
          <span className="bajada__cifras">
            {total
              ? `${Math.floor((recibidos / total) * 100)} % de ${peso(total)}`
              : peso(recibidos)}
            {` · ${peso(velocidad)}/s`}
          </span>
        </div>
      );
    case "enCola":
      return <Estado tipo="neutro">En cola</Estado>;
    case "lista":
      return <Estado tipo="bien">{recibidos ? `Lista · ${peso(recibidos)}` : "Lista"}</Estado>;
    case "noDisponible":
      return <Estado tipo="neutro">Zoom ya la borró</Estado>;
    case "detenida":
      return <Estado tipo="neutro">Detenida</Estado>;
    case "fallida":
      return <Estado tipo="mal">{mensaje ?? "No se pudo descargar"}</Estado>;
  }
}

interface Props {
  trabajos: Trabajo[];
  alLimpiar: (trabajos: Trabajo[]) => void;
}

export function Descargas({ trabajos, alLimpiar }: Props) {
  const [filtro, setFiltro] = useState<EstadoTrabajo>();
  const [limite, setLimite] = useState(POR_PAGINA);

  const cuenta = (estado: EstadoTrabajo) => trabajos.filter((t) => t.estado === estado).length;
  const activos = trabajos.some(estaActivo);
  const pendientes = cuenta("fallida") + cuenta("detenida");
  // Si el filtro se quedó sin filas, se vuelve a mostrar todo.
  const vigente = filtro && cuenta(filtro) > 0 ? filtro : undefined;
  const filas = trabajos
    .filter((t) => !vigente || t.estado === vigente)
    .toSorted((a, b) => (ORDEN.get(a.estado) ?? 0) - (ORDEN.get(b.estado) ?? 0) || a.id - b.id);

  async function hacer(accion: Promise<unknown>) {
    try {
      await accion;
    } catch (e) {
      toast.error(textoError(e));
    }
  }

  return (
    <div className="pagina">
      <header className="cabecera">
        <h1>Descargas</h1>
        <div className="cabecera__accion">
          {activos && (
            <button type="button" className="boton" onClick={() => void hacer(detenerDescargas())}>
              <Square size={16} aria-hidden />
              Detener
            </button>
          )}
          {pendientes > 0 && (
            <button
              type="button"
              className="boton"
              onClick={() => void hacer(reintentarDescargas())}
            >
              Reintentar {numero(pendientes)}
            </button>
          )}
          {!activos && trabajos.length > 0 && (
            <button
              type="button"
              className="boton"
              onClick={() => void hacer(limpiarDescargas().then(alLimpiar))}
            >
              Limpiar lista
            </button>
          )}
          <button type="button" className="boton" onClick={() => void hacer(abrirCarpeta())}>
            <FolderOpen size={16} aria-hidden />
            Abrir carpeta
          </button>
        </div>
      </header>

      {trabajos.length === 0 ? (
        <div className="vacio">Sin descargas. Marca cursos en Cursos para empezar</div>
      ) : (
        <>
          <div className="fichas" role="group" aria-label="Filtrar por estado">
            {ESTADOS.filter(([estado]) => cuenta(estado) > 0).map(([estado, nombre]) => (
              <button
                key={estado}
                type="button"
                className="ficha"
                aria-pressed={vigente === estado}
                onClick={() => setFiltro(vigente === estado ? undefined : estado)}
              >
                {nombre} <strong>{numero(cuenta(estado))}</strong>
              </button>
            ))}
          </div>
          <table className="tabla">
            <thead>
              <tr>
                <th>Archivo</th>
                <th className="tabla__curso">Curso</th>
                <th className="tabla__avance">Avance</th>
              </tr>
            </thead>
            <tbody>
              {filas.slice(0, limite).map((t) => (
                <tr key={t.id}>
                  <td className="recorta" title={t.nombre}>
                    {t.nombre}
                  </td>
                  <td className="recorta tenue" title={t.curso}>
                    {t.curso}
                  </td>
                  <td>
                    <span className="con-accion">
                      <Avance trabajo={t} />
                      {(t.estado === "fallida" || t.estado === "detenida") && (
                        <button
                          type="button"
                          className="enlace"
                          aria-label={`Reintentar ${t.nombre}`}
                          onClick={() => void hacer(reintentarDescargas(t.id))}
                        >
                          Reintentar
                        </button>
                      )}
                    </span>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          {filas.length > limite && (
            <button
              type="button"
              className="boton centrado"
              onClick={() => setLimite(limite + POR_PAGINA)}
            >
              Mostrar más ({numero(filas.length - limite)})
            </button>
          )}
        </>
      )}
    </div>
  );
}
