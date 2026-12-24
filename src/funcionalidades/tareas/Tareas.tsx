import { ExternalLink } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { Estado } from "../../compartido/Estado";
import { fechaConAnio, numero, simple, textoError } from "../../compartido/formato";
import { abrirTarea, type Tarea } from "../../compartido/ordenes";

const POR_PAGINA = 100;

const porHacer = (t: Tarea) =>
  (t.estado === "NOT_DELIVERED" && !t.pasada) || t.estado === "SCHEDULED";

function EstadoTarea({ tarea }: { tarea: Tarea }) {
  switch (tarea.estado) {
    case "NOT_DELIVERED":
      if (tarea.pasada) return <Estado tipo="mal">No entregada</Estado>;
      if (tarea.urgente) return <Estado tipo="aviso">Vence pronto</Estado>;
      return <Estado tipo="neutro">Pendiente</Estado>;
    case "SCHEDULED":
      return <Estado tipo="neutro">Programada</Estado>;
    case "OUT_OF_DATE":
      return <Estado tipo="mal">Vencida</Estado>;
    case "DELIVERED":
      return <Estado tipo="bien">Entregada</Estado>;
    case "DESCONOCIDO":
      return <span className="tenue">—</span>;
  }
}

/** Primero lo que falta hacer, por fecha; después lo demás, de lo más reciente a lo más antiguo. */
function comparar(a: Tarea, b: Tarea) {
  const pendiente = Number(porHacer(b)) - Number(porHacer(a));
  if (pendiente) return pendiente;
  // Sin fecha, al final.
  if (!a.vence || !b.vence) return Number(!a.vence) - Number(!b.vence);
  return porHacer(a) ? a.vence.localeCompare(b.vence) : b.vence.localeCompare(a.vence);
}

interface Props {
  /** `undefined` si todavía no se leyeron los cursos. */
  tareas?: Tarea[];
  verCursos: () => void;
}

export function Tareas({ tareas, verCursos }: Props) {
  const [todas, setTodas] = useState(false);
  const [busqueda, setBusqueda] = useState("");
  const [limite, setLimite] = useState(POR_PAGINA);

  if (!tareas) {
    return (
      <div className="pagina">
        <h1>Tareas</h1>
        <div className="vacio">
          <span>Las tareas se leen junto con los cursos</span>
          <button type="button" className="boton" onClick={verCursos}>
            Ir a Cursos
          </button>
        </div>
      </div>
    );
  }

  const buscado = simple(busqueda.trim());
  const filas = tareas
    .filter((t) => (todas || porHacer(t)) && simple(`${t.titulo} ${t.curso}`).includes(buscado))
    .toSorted(comparar);

  async function abrir(tarea: Tarea) {
    try {
      await abrirTarea(tarea.id);
    } catch (e) {
      toast.error(textoError(e));
    }
  }

  return (
    <div className="pagina">
      <header className="cabecera">
        <h1>Tareas</h1>
      </header>
      <div className="filtros">
        <input
          type="search"
          className="entrada"
          aria-label="Buscar tarea o curso"
          placeholder="Buscar tarea o curso"
          value={busqueda}
          onChange={(e) => setBusqueda(e.target.value)}
        />
        <div className="segmentos" role="radiogroup" aria-label="Mostrar">
          {[false, true].map((opcion) => (
            <label key={String(opcion)}>
              <input
                type="radio"
                name="mostrar"
                checked={todas === opcion}
                onChange={() => setTodas(opcion)}
              />
              {opcion
                ? `Todas ${numero(tareas.length)}`
                : `Por hacer ${numero(tareas.filter(porHacer).length)}`}
            </label>
          ))}
        </div>
      </div>
      {filas.length === 0 ? (
        <div className="vacio">{buscado ? "Ninguna tarea coincide" : "Sin tareas por hacer"}</div>
      ) : (
        <table className="tabla">
          <thead>
            <tr>
              <th>Tarea</th>
              <th className="tabla__curso">Curso</th>
              <th className="tabla__fecha">Vence</th>
              <th className="tabla__estado">Estado</th>
            </tr>
          </thead>
          <tbody>
            {filas.slice(0, limite).map((t, i) => (
              // El portal puede repetir una tarea en dos semanas.
              <tr key={`${t.id}-${i}`}>
                <td>
                  <button
                    type="button"
                    className="titulo-tarea"
                    title={`${t.titulo}\nAbrir en el navegador`}
                    onClick={() => void abrir(t)}
                  >
                    <span className="recorta">{t.titulo || "Sin título"}</span>
                    <ExternalLink size={16} aria-hidden />
                  </button>
                  <span className="nota">
                    {t.tipo}
                    {t.calificada && " · Calificada"}
                    {t.nueva && " · Nueva"}
                  </span>
                </td>
                <td className="recorta tenue" title={t.curso}>
                  {t.curso}
                </td>
                <td className="cifras">{t.vence ? fechaConAnio(t.vence) : "—"}</td>
                <td>
                  <EstadoTarea tarea={t} />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {filas.length > limite && (
        <button
          type="button"
          className="boton centrado"
          onClick={() => setLimite(limite + POR_PAGINA)}
        >
          Mostrar más ({numero(filas.length - limite)})
        </button>
      )}
    </div>
  );
}
