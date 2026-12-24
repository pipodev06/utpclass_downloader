import { BookOpen, Download, type LucideIcon, Settings, SquareCheck } from "lucide-react";
import { useEffect, useState } from "react";
import { Toaster } from "sonner";
import { Estado } from "./compartido/Estado";
import { textoError } from "./compartido/formato";
import { type Ajustes, estadoCuenta, type EstadoCuenta, leerAjustes } from "./compartido/ordenes";
import { Configuracion } from "./funcionalidades/configuracion/Configuracion";

type Seccion = "cursos" | "tareas" | "descargas" | "configuracion";

const SECCIONES: [Seccion, string, LucideIcon][] = [
  ["cursos", "Cursos", BookOpen],
  ["tareas", "Tareas", SquareCheck],
  ["descargas", "Descargas", Download],
  ["configuracion", "Configuración", Settings],
];
const VACIOS: Record<Exclude<Seccion, "configuracion">, string> = {
  cursos: "Sin cursos",
  tareas: "Sin tareas",
  descargas: "Sin descargas",
};
const TEMAS = { windows: undefined, claro: "light", oscuro: "dark" } as const;

export function App() {
  const [seccion, setSeccion] = useState<Seccion>("configuracion");
  const [cuenta, setCuenta] = useState<EstadoCuenta>();
  const [ajustes, setAjustes] = useState<Ajustes>();
  const [error, setError] = useState<string>();

  useEffect(() => {
    Promise.all([estadoCuenta(), leerAjustes()])
      .then(([c, a]) => {
        setCuenta(c);
        setAjustes(a);
      })
      .catch((e: unknown) => setError(textoError(e)));
  }, []);

  const tema = ajustes && TEMAS[ajustes.tema];
  useEffect(() => {
    if (tema) document.documentElement.dataset.theme = tema;
    else delete document.documentElement.dataset.theme;
  }, [tema]);

  return (
    <div className="app">
      <nav className="lateral" aria-label="Secciones">
        <span className="lateral__marca">UTPClass Downloader</span>
        {SECCIONES.map(([id, nombre, Icono]) => (
          <button
            key={id}
            type="button"
            className="lateral__seccion"
            aria-current={seccion === id ? "page" : undefined}
            onClick={() => setSeccion(id)}
          >
            <Icono size={16} aria-hidden />
            {nombre}
          </button>
        ))}
        {cuenta && (
          <div className="lateral__pie">
            <Estado tipo={cuenta.portalVence ? "bien" : "neutro"}>
              {cuenta.portalVence ? "Conectado" : "Sin conexión al portal"}
            </Estado>
          </div>
        )}
      </nav>
      <main className="contenido">
        {error && <Estado tipo="mal">{error}</Estado>}
        {cuenta && ajustes && (
          // Se oculta en vez de desmontarse: un inicio de sesión en curso sigue mostrándose.
          <div hidden={seccion !== "configuracion"}>
            <Configuracion
              cuenta={cuenta}
              ajustes={ajustes}
              alCambiarCuenta={setCuenta}
              alCambiarAjustes={setAjustes}
            />
          </div>
        )}
        {seccion !== "configuracion" && <Vacio texto={VACIOS[seccion]} />}
      </main>
      <Toaster position="bottom-right" />
    </div>
  );
}

function Vacio({ texto }: { texto: string }) {
  return <div className="vacio">{texto}</div>;
}
