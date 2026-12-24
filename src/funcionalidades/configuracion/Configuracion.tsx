import type { ReactNode } from "react";
import { toast } from "sonner";
import { textoError } from "../../compartido/formato";
import {
  type Ajustes,
  elegirCarpeta,
  type EstadoCuenta,
  guardarAjustes,
  type Tema,
} from "../../compartido/ordenes";
import { Cuenta } from "./Cuenta";

const TEMAS: [Tema, string][] = [
  ["windows", "Windows"],
  ["claro", "Claro"],
  ["oscuro", "Oscuro"],
];
const PARALELOS = [1, 2, 3, 4, 5, 6, 7, 8];

function Grupo({ titulo, children }: { titulo: string; children: ReactNode }) {
  return (
    <section className="grupo">
      <h2>{titulo}</h2>
      {children}
    </section>
  );
}

interface Props {
  cuenta: EstadoCuenta;
  ajustes: Ajustes;
  alCambiarCuenta: (cuenta: EstadoCuenta) => void;
  alCambiarAjustes: (ajustes: Ajustes) => void;
}

export function Configuracion({ cuenta, ajustes, alCambiarCuenta, alCambiarAjustes }: Props) {
  async function aplicar(cambio: Promise<Ajustes>) {
    try {
      alCambiarAjustes(await cambio);
    } catch (error) {
      toast.error(textoError(error));
    }
  }

  return (
    <div className="configuracion">
      <h1>Configuración</h1>
      <Grupo titulo="Cuenta UTP">
        <Cuenta cuenta={cuenta} alCambiar={alCambiarCuenta} />
      </Grupo>
      <Grupo titulo="Descargas">
        <div className="grupo__cuerpo">
          <div className="carpeta">
            <span className="carpeta__ruta" title={ajustes.carpeta}>
              {ajustes.carpeta}
            </span>
            <button type="button" className="boton" onClick={() => void aplicar(elegirCarpeta())}>
              Cambiar carpeta
            </button>
          </div>
          <div className="fila">
            <label htmlFor="paralelo">Descargas a la vez</label>
            <select
              id="paralelo"
              className="entrada numero"
              value={ajustes.paralelo}
              onChange={(e) => void aplicar(guardarAjustes(Number(e.target.value), ajustes.tema))}
            >
              {PARALELOS.map((n) => (
                <option key={n}>{n}</option>
              ))}
            </select>
          </div>
        </div>
      </Grupo>
      <Grupo titulo="Apariencia">
        <div className="segmentos" role="radiogroup" aria-label="Tema">
          {TEMAS.map(([tema, nombre]) => (
            <label key={tema}>
              <input
                type="radio"
                name="tema"
                checked={ajustes.tema === tema}
                onChange={() => void aplicar(guardarAjustes(ajustes.paralelo, tema))}
              />
              {nombre}
            </label>
          ))}
        </div>
      </Grupo>
    </div>
  );
}
