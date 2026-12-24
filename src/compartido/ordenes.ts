import { invoke } from "@tauri-apps/api/core";

export interface EstadoCuenta {
  usuario: string;
  tieneContrasena: boolean;
  recordada: boolean;
  portalVence: number | null;
  zoomIniciado: number | null;
}

export type Tema = "windows" | "claro" | "oscuro";

export interface Ajustes {
  carpeta: string;
  paralelo: number;
  tema: Tema;
}

export interface Credenciales {
  usuario: string;
  /** Vacía si se usa la que la app ya tiene. */
  contrasena: string;
  recordar: boolean;
}

export const estadoCuenta = () => invoke<EstadoCuenta>("estado_cuenta");
export const iniciarSesion = (c: Credenciales) => invoke<EstadoCuenta>("iniciar_sesion", { ...c });
export const iniciarZoom = (c: Credenciales) => invoke<EstadoCuenta>("iniciar_zoom", { ...c });
export const olvidarContrasena = () => invoke<EstadoCuenta>("olvidar_contrasena");
export const cerrarSesion = () => invoke<EstadoCuenta>("cerrar_sesion");
export const leerAjustes = () => invoke<Ajustes>("leer_ajustes");
export const guardarAjustes = (paralelo: number, tema: Tema) =>
  invoke<Ajustes>("guardar_ajustes", { paralelo, tema });
export const elegirCarpeta = () => invoke<Ajustes>("elegir_carpeta");
