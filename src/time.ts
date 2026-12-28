/** Minutos até a primeira hora, depois só as horas. */
export function playTime(seconds: number) {
  const minutes = Math.floor(seconds / 60);
  return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60).toLocaleString("pt-BR")} h`;
}
