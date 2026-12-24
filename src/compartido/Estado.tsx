import { Circle, CircleAlert, CircleCheck, LoaderCircle, TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";

const TIPOS = {
  bien: CircleCheck,
  mal: CircleAlert,
  aviso: TriangleAlert,
  neutro: Circle,
  cargando: LoaderCircle,
};

interface Props {
  tipo: keyof typeof TIPOS;
  id?: string;
  children: ReactNode;
}

/** Un estado siempre lleva ícono y texto, además del color. */
export function Estado({ tipo, id, children }: Props) {
  const Icono = TIPOS[tipo];
  return (
    <span id={id} className={`estado estado--${tipo}`}>
      <Icono size={16} aria-hidden className={tipo === "cargando" ? "gira" : undefined} />
      <span>{children}</span>
    </span>
  );
}
