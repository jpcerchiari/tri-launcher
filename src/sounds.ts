/** Sons curtos gerados na hora; não há arquivos de áudio no app. */
const tunes = { done: [660, 880], error: [330, 247] };

let context: AudioContext | undefined;

export function playSound(tune: keyof typeof tunes) {
  // O contexto só existe depois do primeiro som, porque carrega o GStreamer.
  context ??= new AudioContext();
  const start = context.currentTime;
  for (const [index, frequency] of tunes[tune].entries()) {
    const oscillator = context.createOscillator();
    const gain = context.createGain();
    const at = start + index * 0.09;
    oscillator.type = "sine";
    oscillator.frequency.value = frequency;
    gain.gain.setValueAtTime(0.0001, at);
    gain.gain.exponentialRampToValueAtTime(0.12, at + 0.01);
    gain.gain.exponentialRampToValueAtTime(0.0001, at + 0.16);
    oscillator.connect(gain).connect(context.destination);
    oscillator.start(at);
    oscillator.stop(at + 0.17);
  }
}
