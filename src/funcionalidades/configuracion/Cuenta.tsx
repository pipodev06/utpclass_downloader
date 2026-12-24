import { listen } from "@tauri-apps/api/event";
import { Eye, EyeOff } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Estado } from "../../compartido/Estado";
import { fechaCorta, textoError } from "../../compartido/formato";
import {
  cerrarSesion,
  type Credenciales,
  type EstadoCuenta,
  iniciarSesion,
  iniciarZoom,
  olvidarContrasena,
} from "../../compartido/ordenes";

type Servicio = "portal" | "zoom";

const INICIAR: Record<Servicio, (c: Credenciales) => Promise<EstadoCuenta>> = {
  portal: iniciarSesion,
  zoom: iniciarZoom,
};

interface Props {
  cuenta: EstadoCuenta;
  alCambiar: (cuenta: EstadoCuenta) => void;
}

export function Cuenta({ cuenta, alCambiar }: Props) {
  const [usuario, setUsuario] = useState(cuenta.usuario);
  const [contrasena, setContrasena] = useState("");
  const [visible, setVisible] = useState(false);
  const [recordar, setRecordar] = useState(cuenta.recordada);
  const [revisar, setRevisar] = useState(false);
  const [enCurso, setEnCurso] = useState<Servicio | null>(null);
  const [ventana, setVentana] = useState(false);
  const [errores, setErrores] = useState<Partial<Record<Servicio, string>>>({});
  const campoUsuario = useRef<HTMLInputElement>(null);
  const campoContrasena = useRef<HTMLInputElement>(null);
  const dialogo = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const escucha = listen("ventana-abierta", () => setVentana(true));
    return () => void escucha.then((dejar) => dejar());
  }, []);

  const sirveLaGuardada = cuenta.tieneContrasena && usuario.trim() === cuenta.usuario;
  const faltaUsuario = !usuario.trim();
  const faltaContrasena = !contrasena && !sirveLaGuardada;

  // Con la sesión iniciada no hay nada que hacer, salvo que se escriban otros datos.
  const mismaCuenta = !contrasena && usuario.trim() === cuenta.usuario;
  const portalListo = mismaCuenta && cuenta.portalVence !== null && !errores.portal;
  const zoomListo = mismaCuenta && cuenta.zoomIniciado !== null && !errores.zoom;

  async function iniciar(servicio: Servicio) {
    setRevisar(true);
    if (faltaUsuario) return campoUsuario.current?.focus();
    if (faltaContrasena) return campoContrasena.current?.focus();
    setErrores({ ...errores, [servicio]: undefined });
    setVentana(false);
    setEnCurso(servicio);
    try {
      alCambiar(await INICIAR[servicio]({ usuario, contrasena, recordar }));
      setContrasena("");
      setVisible(false);
      setRevisar(false);
    } catch (error) {
      setErrores((previos) => ({ ...previos, [servicio]: textoError(error) }));
    } finally {
      setEnCurso(null);
    }
  }

  async function cambiarRecordar(marcado: boolean) {
    setRecordar(marcado);
    if (marcado || !cuenta.recordada) return;
    try {
      alCambiar(await olvidarContrasena());
      toast.success("Contraseña borrada de este equipo");
    } catch (error) {
      setRecordar(true);
      toast.error(textoError(error));
    }
  }

  async function salir() {
    dialogo.current?.close();
    try {
      alCambiar(await cerrarSesion());
      setUsuario("");
      setContrasena("");
      setRecordar(false);
      setRevisar(false);
      setErrores({});
      toast.success("Sesión cerrada");
    } catch (error) {
      toast.error(textoError(error));
    }
  }

  function estadoDe(servicio: Servicio) {
    if (enCurso === servicio) {
      return (
        <Estado tipo="cargando">
          {ventana
            ? "Completa el inicio de sesión en la ventana de Edge"
            : "Iniciando sesión, puede tardar hasta un minuto"}
        </Estado>
      );
    }
    const error = errores[servicio];
    if (error) return <Estado tipo="mal">{error}</Estado>;
    if (servicio === "portal" && cuenta.portalVence) {
      return <Estado tipo="bien">Conectado hasta {fechaCorta(cuenta.portalVence)}</Estado>;
    }
    if (servicio === "zoom" && cuenta.zoomIniciado) {
      return <Estado tipo="bien">Sesión iniciada el {fechaCorta(cuenta.zoomIniciado)}</Estado>;
    }
    return <Estado tipo="neutro">Sin iniciar</Estado>;
  }

  return (
    <form
      className="grupo__cuerpo"
      noValidate
      onSubmit={(evento) => {
        evento.preventDefault();
        void iniciar("portal");
      }}
    >
      <div className="credenciales">
        <div className="campo">
          <label htmlFor="usuario">Usuario</label>
          <input
            ref={campoUsuario}
            id="usuario"
            className="entrada"
            placeholder="U12345678"
            autoComplete="off"
            spellCheck={false}
            value={usuario}
            disabled={enCurso !== null}
            aria-invalid={revisar && faltaUsuario}
            aria-describedby={revisar && faltaUsuario ? "error-usuario" : undefined}
            onChange={(e) => setUsuario(e.target.value)}
          />
          {revisar && faltaUsuario && (
            <Estado tipo="mal" id="error-usuario">
              Escribe tu usuario
            </Estado>
          )}
        </div>
        <div className="campo">
          <label htmlFor="contrasena">Contraseña</label>
          <div className="con-boton">
            <input
              ref={campoContrasena}
              id="contrasena"
              className="entrada"
              type={visible ? "text" : "password"}
              placeholder={sirveLaGuardada ? "Ya ingresada" : undefined}
              autoComplete="off"
              spellCheck={false}
              value={contrasena}
              disabled={enCurso !== null}
              aria-invalid={revisar && faltaContrasena}
              aria-describedby={revisar && faltaContrasena ? "error-contrasena" : undefined}
              onChange={(e) => setContrasena(e.target.value)}
            />
            <button
              type="button"
              className="boton boton--icono"
              aria-label={visible ? "Ocultar contraseña" : "Mostrar contraseña"}
              title={visible ? "Ocultar contraseña" : "Mostrar contraseña"}
              onClick={() => setVisible(!visible)}
            >
              {visible ? <EyeOff size={16} /> : <Eye size={16} />}
            </button>
          </div>
          {revisar && faltaContrasena && (
            <Estado tipo="mal" id="error-contrasena">
              Escribe tu contraseña
            </Estado>
          )}
        </div>
      </div>

      <div>
        <label className="casilla">
          <input
            type="checkbox"
            checked={recordar}
            disabled={enCurso !== null}
            onChange={(e) => void cambiarRecordar(e.target.checked)}
          />
          Recordar en este equipo
        </label>
        <p className="nota">
          {recordar
            ? "Se guarda en el Administrador de credenciales de Windows al iniciar sesión."
            : "La contraseña se borra al cerrar la app."}
        </p>
      </div>

      <div className="servicios" aria-live="polite">
        <div className="servicio">
          <span className="servicio__nombre">Portal</span>
          {estadoDe("portal")}
          <button
            type="submit"
            className="boton boton--principal"
            disabled={enCurso !== null || portalListo}
            title={portalListo ? "La sesión ya está iniciada" : undefined}
          >
            Iniciar sesión
          </button>
        </div>
        <div className="servicio">
          <span className="servicio__nombre">Zoom</span>
          {estadoDe("zoom")}
          <button
            type="button"
            className="boton"
            disabled={enCurso !== null || zoomListo}
            title={zoomListo ? "La sesión ya está iniciada" : undefined}
            onClick={() => void iniciar("zoom")}
          >
            Iniciar sesión en Zoom
          </button>
        </div>
      </div>

      <div>
        <button
          type="button"
          className="boton boton--peligro"
          disabled={enCurso !== null}
          onClick={() => dialogo.current?.showModal()}
        >
          Cerrar sesión y borrar datos
        </button>
      </div>

      <dialog ref={dialogo} className="dialogo" aria-labelledby="titulo-salir">
        <h2 id="titulo-salir">¿Cerrar sesión?</h2>
        <p>
          Se borran de este equipo tu usuario, tu contraseña, la lista de cursos y las sesiones del
          portal y de Zoom. Los archivos descargados se conservan.
        </p>
        <div className="dialogo__acciones">
          <button type="button" className="boton" onClick={() => dialogo.current?.close()}>
            Cancelar
          </button>
          <button type="button" className="boton boton--peligro" onClick={() => void salir()}>
            Cerrar sesión
          </button>
        </div>
      </dialog>
    </form>
  );
}
