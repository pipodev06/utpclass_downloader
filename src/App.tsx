import { listen } from "@tauri-apps/api/event";
import { BookOpen, Download, type LucideIcon, Settings, SquareCheck } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { toast, Toaster } from "sonner";
import { Estado } from "./compartido/Estado";
import { textoError } from "./compartido/formato";
import { type Ajustes, estadoCuenta, type EstadoCuenta, leerAjustes } from "./compartido/ordenes";
import { usarActualizacion } from "./compartido/usarActualizacion";
import { Configuracion } from "./funcionalidades/configuracion/Configuracion";
import { Cursos } from "./funcionalidades/cursos/Cursos";
import { usarCursos } from "./funcionalidades/cursos/usarCursos";
import { Descargas } from "./funcionalidades/descargas/Descargas";
import { estaActivo, usarDescargas } from "./funcionalidades/descargas/usarDescargas";
import { Tareas } from "./funcionalidades/tareas/Tareas";

type Seccion = "cursos" | "tareas" | "descargas" | "configuracion";

const SECCIONES: [Seccion, string, LucideIcon][] = [
  ["cursos", "Cursos", BookOpen],
  ["tareas", "Tareas", SquareCheck],
  ["descargas", "Descargas", Download],
  ["configuracion", "Configuración", Settings],
];
const TEMAS = { windows: undefined, claro: "light", oscuro: "dark" } as const;
/** Cada cuánto se recuentan los archivos descargados mientras hay descargas. */
const RECUENTO = 5000;

export function App() {
  const [elegida, setSeccion] = useState<Seccion>();
  const [cuenta, setCuenta] = useState<EstadoCuenta>();
  const [ajustes, setAjustes] = useState<Ajustes>();
  const [error, setError] = useState<string>();
  const contenido = useRef<HTMLElement>(null);

  const revisarCuenta = useCallback(() => {
    estadoCuenta()
      .then(setCuenta)
      .catch((e: unknown) => setError(textoError(e)));
  }, []);
  const actualizacion = usarActualizacion();
  const cursos = usarCursos(revisarCuenta);
  const { trabajos, reemplazar } = usarDescargas();
  const activas = trabajos.some(estaActivo);
  const { refrescar } = cursos;

  useEffect(() => {
    revisarCuenta();
    leerAjustes()
      .then(setAjustes)
      .catch((e: unknown) => setError(textoError(e)));
    // La sesión pudo vencer mientras la app estaba en segundo plano.
    window.addEventListener("focus", revisarCuenta);
    const ventana = listen("ventana-abierta", () =>
      toast("Completa el inicio de sesión en la ventana de Edge"),
    );
    return () => {
      window.removeEventListener("focus", revisarCuenta);
      void ventana.then((dejar) => dejar());
    };
  }, [revisarCuenta]);

  useEffect(() => {
    if (!activas) return;
    const recuento = setInterval(() => void refrescar(), RECUENTO);
    return () => {
      clearInterval(recuento);
      void refrescar();
      // Zoom pudo pedir iniciar sesión otra vez.
      revisarCuenta();
    };
  }, [activas, refrescar, revisarCuenta]);

  const tema = ajustes && TEMAS[ajustes.tema];
  useEffect(() => {
    if (tema) document.documentElement.dataset.theme = tema;
    else delete document.documentElement.dataset.theme;
  }, [tema]);

  const conCuenta = Boolean(cuenta && (cuenta.portalVence || cuenta.tieneContrasena));
  const seccion = elegida ?? (conCuenta ? "cursos" : "configuracion");

  // Cada sección empieza desde arriba.
  useEffect(() => {
    contenido.current?.scrollTo(0, 0);
  }, [seccion]);

  const enLote = trabajos.filter((t) => t.estado !== "detenida");
  const avances: Partial<Record<Seccion, string>> = {
    cursos: cursos.progreso && `${cursos.progreso.leidos}/${cursos.progreso.filas.length}`,
    descargas: activas
      ? `${enLote.filter((t) => !estaActivo(t)).length}/${enLote.length}`
      : undefined,
  };

  function cambiarCuenta(nueva: EstadoCuenta) {
    setCuenta(nueva);
    // Al cerrar sesión o cambiar de cuenta, la app borra la lista de cursos.
    void refrescar();
  }

  function cambiarAjustes(nuevos: Ajustes) {
    setAjustes(nuevos);
    // En otra carpeta, lo ya descargado es distinto.
    if (nuevos.carpeta !== ajustes?.carpeta) void refrescar();
  }

  return (
    <div className="app">
      <nav className="lateral" aria-label="Secciones">
        <span className="lateral__marca">UTPClass Downloader</span>
        {SECCIONES.map(([id, nombre, Icono]) => (
          <button
            key={id}
            type="button"
            className="lateral__seccion"
            aria-current={cuenta && seccion === id ? "page" : undefined}
            onClick={() => setSeccion(id)}
          >
            <Icono size={16} aria-hidden />
            {nombre}
            {avances[id] && <span className="lateral__avance">{avances[id]}</span>}
          </button>
        ))}
        {cuenta && (
          <div className="lateral__pie">
            {actualizacion.nueva && (
              <button
                type="button"
                className="boton boton--principal"
                // Instalar cierra la app y cortaría las descargas.
                disabled={activas || actualizacion.ocupada}
                title={activas ? "Espera a que terminen las descargas" : undefined}
                onClick={() => void actualizacion.instalar()}
              >
                {actualizacion.ocupada ? "Descargando" : `Actualizar a ${actualizacion.nueva}`}
              </button>
            )}
            <Estado tipo={cuenta.portalVence ? "bien" : "neutro"}>
              {cuenta.portalVence ? "Conectado" : "Sin conexión al portal"}
            </Estado>
          </div>
        )}
      </nav>
      <main className="contenido" ref={contenido}>
        {error && <Estado tipo="mal">{error}</Estado>}
        {cuenta && ajustes && (
          <>
            {/* Se oculta en vez de desmontarse: un inicio de sesión en curso sigue mostrándose. */}
            <div hidden={seccion !== "configuracion"}>
              <Configuracion
                cuenta={cuenta}
                ajustes={ajustes}
                actualizacion={actualizacion}
                alCambiarCuenta={cambiarCuenta}
                alCambiarAjustes={cambiarAjustes}
              />
            </div>
            {seccion === "cursos" && (
              <Cursos
                cursos={cursos}
                conCuenta={conCuenta}
                verConfiguracion={() => setSeccion("configuracion")}
                verDescargas={() => setSeccion("descargas")}
              />
            )}
            {seccion === "tareas" && (
              <Tareas tareas={cursos.listado?.tareas} verCursos={() => setSeccion("cursos")} />
            )}
            {seccion === "descargas" && <Descargas trabajos={trabajos} alLimpiar={reemplazar} />}
          </>
        )}
      </main>
      <Toaster position="top-center" theme={tema ?? "system"} />
    </div>
  );
}
