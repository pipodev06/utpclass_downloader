interface Props {
  /** De 0 a 1; sin valor, todavía no se sabe. */
  valor?: number;
  etiqueta: string;
}

/** Barra de avance. */
export function Barra({ valor, etiqueta }: Props) {
  const porcentaje = valor === undefined ? undefined : Math.round(valor * 100);
  return (
    <div
      className="barra"
      role="progressbar"
      aria-label={etiqueta}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={porcentaje}
    >
      <div style={{ width: `${porcentaje ?? 0}%` }} />
    </div>
  );
}
