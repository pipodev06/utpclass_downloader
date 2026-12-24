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

export interface Curso {
  id: string;
  nombre: string;
  periodo: string;
  materiales: number;
  materialesListos: number;
  grabaciones: number;
  grabacionesListas: number;
  /** Zoom ya las borró. */
  grabacionesNoDisponibles: number;
  youtube: number;
  /** El portal no respondió por este curso: los datos son los de la lectura anterior. */
  error: boolean;
}

export interface Tarea {
  id: string;
  curso: string;
  tipo: string;
  titulo: string;
  estado: "NOT_DELIVERED" | "SCHEDULED" | "OUT_OF_DATE" | "DELIVERED" | "DESCONOCIDO";
  calificada: boolean;
  /** `2026-12-24T23:59`, en hora de Lima. */
  vence: string | null;
  urgente: boolean;
  pasada: boolean;
  nueva: boolean;
}

export interface Listado {
  fecha: string;
  cursos: Curso[];
  tareas: Tarea[];
}

export type Lectura =
  | { paso: "cursos"; cursos: [id: string, nombre: string, periodo: string][] }
  | { paso: "curso"; curso: Curso };

export type TipoArchivo = "material" | "grabacion";

export type EstadoTrabajo =
  | "enCola"
  | "enCurso"
  | "lista"
  | "noDisponible"
  | "fallida"
  | "detenida";

export interface Trabajo {
  id: number;
  tipo: TipoArchivo;
  curso: string;
  nombre: string;
  estado: EstadoTrabajo;
  mensaje: string | null;
  recibidos: number;
  total: number | null;
  /** Bytes por segundo. */
  velocidad: number;
}

export const verCursos = () => invoke<Listado | null>("ver_cursos");
export const leerCursos = () => invoke<Listado>("leer_cursos");
export const descargar = (cursos: string[], tipo: TipoArchivo) =>
  invoke<number>("descargar", { cursos, tipo });
export const verDescargas = () => invoke<Trabajo[]>("ver_descargas");
export const detenerDescargas = () => invoke<void>("detener_descargas");
export const reintentarDescargas = (id?: number) =>
  invoke<void>("reintentar_descargas", { id: id ?? null });
export const limpiarDescargas = () => invoke<Trabajo[]>("limpiar_descargas");
export const abrirCarpeta = () => invoke<void>("abrir_carpeta");
/** Número de la versión nueva, si la hay. */
export const buscarActualizacion = () => invoke<string | null>("buscar_actualizacion");
export const instalarActualizacion = () => invoke<void>("instalar_actualizacion");
export const abrirTarea = (id: string) => invoke<void>("abrir_tarea", { id });
