import { RefreshCw } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { Barra } from "../../compartido/Barra";
import { Estado } from "../../compartido/Estado";
import { fechaCorta, numero, simple, textoError } from "../../compartido/formato";
import { descargar, type TipoArchivo } from "../../compartido/ordenes";
import type { EstadoCursos, Fila } from "./usarCursos";

const TODOS = "";

function Cantidad({ listos, total }: { listos?: number; total?: number }) {
  if (listos === undefined || total === undefined) return <span className="tenue">—</span>;
  if (total === 0) return <span className="tenue">0</span>;
  return (
    <>
      {numero(listos)}
      <span className="tenue"> / {numero(total)}</span>
    </>
  );
}

function EstadoFila({ fila, alReintentar }: { fila: Fila; alReintentar: () => void }) {
  if (fila.leyendo) return <Estado tipo="cargando">Leyendo</Estado>;
  const { datos } = fila;
  if (!datos) return null;
  if (datos.error) {
    return (
      <span className="con-accion">
        <Estado tipo="mal">No se pudo leer</Estado>
        <button type="button" className="enlace" onClick={alReintentar}>
          Reintentar
        </button>
      </span>
    );
  }
  const completo =
    datos.materialesListos === datos.materiales &&
    datos.grabacionesListas + datos.grabacionesNoDisponibles === datos.grabaciones;
  const borradas = datos.grabacionesNoDisponibles;
  let texto = "Leído";
  if (completo && datos.materiales + datos.grabaciones > 0) {
    texto = borradas > 0 ? "Al día" : "Todo descargado";
  }
  return (
    <Estado tipo="bien">
      {texto}
      {borradas > 0 && (
        <span className="nota" title="Zoom ya no las tiene, así que no se pueden bajar">
          {numero(borradas)} {borradas === 1 ? "borrada" : "borradas"} de Zoom
        </span>
      )}
    </Estado>
  );
}

interface Props {
  cursos: EstadoCursos;
  conCuenta: boolean;
  verConfiguracion: () => void;
  verDescargas: () => void;
}

export function Cursos({ cursos, conCuenta, verConfiguracion, verDescargas }: Props) {
  const { listado, filas, progreso, leyendo, error, leer, refrescar } = cursos;
  const [busqueda, setBusqueda] = useState("");
  const [periodo, setPeriodo] = useState(TODOS);
  const [elegidos, setElegidos] = useState<ReadonlySet<string>>(new Set());
  const [agregando, setAgregando] = useState(false);

  const periodos = [...new Set(filas.map((f) => f.periodo))].toSorted().toReversed();
  const buscado = simple(busqueda.trim());
  const visibles = filas.filter(
    (f) => (periodo === TODOS || f.periodo === periodo) && simple(f.nombre).includes(buscado),
  );
  // Solo cuenta lo que se ve: nada se descarga por una selección oculta tras un filtro.
  const marcados = visibles.filter((f) => elegidos.has(f.id));
  const todos = visibles.length > 0 && marcados.length === visibles.length;

  function marcar(ids: string[], marcado: boolean) {
    const nuevos = new Set(elegidos);
    for (const id of ids) {
      if (marcado) nuevos.add(id);
      else nuevos.delete(id);
    }
    setElegidos(nuevos);
  }

  async function bajar(tipo: TipoArchivo) {
    setAgregando(true);
    try {
      const ids = marcados.map((f) => f.id);
      const agregados = await descargar(ids, tipo);
      if (agregados === 0) {
        toast("No falta nada por descargar");
      } else {
        const archivos = agregados === 1 ? "1 archivo" : `${numero(agregados)} archivos`;
        toast.success(`${archivos} en cola`, {
          action: { label: "Ver descargas", onClick: verDescargas },
        });
      }
      setElegidos(new Set());
      void refrescar();
    } catch (e) {
      toast.error(textoError(e));
    } finally {
      setAgregando(false);
    }
  }

  return (
    <div className="pagina">
      <header className="cabecera">
        <h1>Cursos</h1>
        {listado && !leyendo && (
          <span className="tenue">Última lectura: {fechaCorta(listado.fecha)}</span>
        )}
        <button
          type="button"
          className="boton boton--principal cabecera__accion"
          disabled={leyendo || !conCuenta}
          onClick={() => void leer()}
        >
          <RefreshCw size={16} aria-hidden className={leyendo ? "gira" : undefined} />
          {listado ? "Actualizar" : "Leer cursos"}
        </button>
      </header>

      {leyendo && (
        <div className="avance" aria-live="polite">
          <span>
            {progreso
              ? `Leyendo cursos: ${progreso.leidos} de ${progreso.filas.length}`
              : "Conectando con el portal"}
          </span>
          <Barra
            etiqueta="Lectura de cursos"
            valor={progreso ? progreso.leidos / Math.max(progreso.filas.length, 1) : undefined}
          />
        </div>
      )}
      {error && <Estado tipo="mal">{error}</Estado>}

      {filas.length === 0 && !leyendo && listado !== undefined && (
        <div className="vacio">
          <span>{conCuenta ? "Sin cursos leídos" : "Inicia sesión para leer tus cursos"}</span>
          {!conCuenta && (
            <button type="button" className="boton" onClick={verConfiguracion}>
              Ir a Configuración
            </button>
          )}
        </div>
      )}

      {filas.length > 0 && (
        <>
          <div className="filtros">
            <input
              type="search"
              className="entrada"
              aria-label="Buscar curso"
              placeholder="Buscar curso"
              value={busqueda}
              onChange={(e) => setBusqueda(e.target.value)}
            />
            <select
              className="entrada"
              aria-label="Periodo"
              value={periodo}
              onChange={(e) => setPeriodo(e.target.value)}
            >
              <option value={TODOS}>Todos los periodos</option>
              {periodos.map((p) => (
                <option key={p}>{p}</option>
              ))}
            </select>
          </div>
          <table className="tabla">
            <thead>
              <tr>
                <th className="tabla__casilla">
                  <input
                    type="checkbox"
                    aria-label="Marcar todos"
                    checked={todos}
                    ref={(e) => {
                      if (e) e.indeterminate = marcados.length > 0 && !todos;
                    }}
                    onChange={(e) =>
                      marcar(
                        visibles.map((f) => f.id),
                        e.target.checked,
                      )
                    }
                  />
                </th>
                <th>Curso</th>
                <th className="tabla__periodo">Periodo</th>
                <th className="numero-celda" title="Descargados / total">
                  Materiales
                </th>
                <th className="numero-celda" title="Descargadas / total">
                  Grabaciones
                </th>
                <th className="tabla__estado">Estado</th>
              </tr>
            </thead>
            <tbody>
              {visibles.map((f) => (
                <tr key={f.id}>
                  <td className="tabla__casilla">
                    <input
                      type="checkbox"
                      aria-label={`Marcar ${f.nombre}`}
                      checked={elegidos.has(f.id)}
                      onChange={(e) => marcar([f.id], e.target.checked)}
                    />
                  </td>
                  <td className="recorta" title={f.nombre}>
                    {f.nombre}
                  </td>
                  <td className="tenue">{f.periodo}</td>
                  <td className="numero-celda">
                    <Cantidad listos={f.datos?.materialesListos} total={f.datos?.materiales} />
                  </td>
                  <td className="numero-celda">
                    <Cantidad listos={f.datos?.grabacionesListas} total={f.datos?.grabaciones} />
                  </td>
                  <td>
                    <EstadoFila fila={f} alReintentar={() => void leer()} />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          {visibles.length === 0 && <p className="tenue">Ningún curso coincide</p>}
        </>
      )}

      {marcados.length > 0 && (
        <div className="lote">
          <span>
            {marcados.length === 1 ? "1 seleccionado" : `${marcados.length} seleccionados`}
          </span>
          <button
            type="button"
            className="boton boton--principal"
            disabled={agregando || leyendo}
            onClick={() => void bajar("material")}
          >
            Descargar materiales
          </button>
          <button
            type="button"
            className="boton"
            disabled={agregando || leyendo}
            title="Cada grabación puede pesar hasta 2 GB"
            onClick={() => void bajar("grabacion")}
          >
            Descargar grabaciones
          </button>
        </div>
      )}
    </div>
  );
}
