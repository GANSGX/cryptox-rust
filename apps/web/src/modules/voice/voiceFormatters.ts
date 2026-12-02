export const VOICE_WAVEFORM_BAR_COUNT = 64;
export const LIVE_SAMPLE_INTERVAL_MS = 45;

export interface LiveWaveformSample {
  amp: number;
  bornPerfMs: number;
}

export const FALLBACK_WAVEFORM_BARS: number[] = Array.from(
  { length: VOICE_WAVEFORM_BAR_COUNT },
  (_, i) => Math.round(42 + 95 * Math.abs(Math.sin(i * 0.39)))
);

export const ICON_MORPH_SPRING = {
  type: "spring" as const,
  stiffness: 520,
  damping: 32,
  mass: 0.5,
};

export function pickSupportedVoiceMimeType(): string {
  if (typeof MediaRecorder === "undefined") {
    return "audio/webm";
  }
  const candidates = [
    "audio/webm;codecs=opus",
    "audio/ogg;codecs=opus",
    "audio/webm",
    "audio/mp4",
  ];
  for (const mime of candidates) {
    if (MediaRecorder.isTypeSupported(mime)) {
      return mime;
    }
  }
  return "";
}

/**
 * Форматирует таймер записи в точности как в Telegram Web: `0:05,28` (`M:SS,CC`).
 */
export function formatVoiceRecorderTimer(ms: number): string {
  const clamped = Math.max(0, Math.floor(ms));
  const totalSeconds = Math.floor(clamped / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  const centiseconds = Math.floor((clamped % 1000) / 10);
  return `${minutes}:${String(seconds).padStart(2, "0")},${String(centiseconds).padStart(2, "0")}`;
}

/**
 * Короткий формат длительности для баббла чата: `0:05` или `2:53`.
 */
export function formatVoiceDurationShort(ms: number): string {
  const totalSeconds = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

/**
 * Формат времени для верхней плашки плеера как в ТГ: `00:02` (`MM:SS`).
 */
export function formatTopPlayerElapsed(ms: number): string {
  const totalSeconds = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}

/**
 * Форматирует дату отправки ГС для верхней плашки плеера: `Сегодня в 17:19` / `Вчера в 17:19` / `1 дек в 17:19`.
 */
export function formatVoiceSentTimestampLabel(tsMs: number): string {
  if (!tsMs) return "";
  const d = new Date(tsMs);
  const now = new Date();
  const timePart = d.toLocaleTimeString("ru-RU", {
    hour: "2-digit",
    minute: "2-digit",
  });

  const sameDay =
    d.getFullYear() === now.getFullYear() &&
    d.getMonth() === now.getMonth() &&
    d.getDate() === now.getDate();
  if (sameDay) {
    return `Сегодня в ${timePart}`;
  }

  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  const isYesterday =
    d.getFullYear() === yesterday.getFullYear() &&
    d.getMonth() === yesterday.getMonth() &&
    d.getDate() === yesterday.getDate();
  if (isYesterday) {
    return `Вчера в ${timePart}`;
  }

  const datePart = d.toLocaleDateString("ru-RU", {
    day: "numeric",
    month: "short",
  });
  return `${datePart} в ${timePart}`;
}

/**
 * Квантует живые отсчёты амплитуды `0..1` в 64 аккуратных столбика `0..255` для хранения в Protobuf.
 */
export function quantizeWaveformTo64Bars(
  samples: LiveWaveformSample[]
): Uint8Array {
  const out = new Uint8Array(VOICE_WAVEFORM_BAR_COUNT);
  if (samples.length === 0) {
    out.fill(14);
    return out;
  }

  let globalPeak = 0.05;
  for (const s of samples) {
    if (s.amp > globalPeak) {
      globalPeak = s.amp;
    }
  }

  for (let i = 0; i < VOICE_WAVEFORM_BAR_COUNT; i++) {
    const startIdx = Math.floor(
      (i * samples.length) / VOICE_WAVEFORM_BAR_COUNT
    );
    const endIdx = Math.max(
      startIdx + 1,
      Math.floor(((i + 1) * samples.length) / VOICE_WAVEFORM_BAR_COUNT)
    );
    let bucketSum = 0;
    let bucketMax = 0;
    let count = 0;
    for (let j = startIdx; j < endIdx && j < samples.length; j++) {
      const v = samples[j].amp;
      bucketSum += v;
      if (v > bucketMax) bucketMax = v;
      count += 1;
    }
    const avg = count > 0 ? bucketSum / count : 0;
    const combined = bucketMax * 0.68 + avg * 0.32;
    const norm = Math.min(1, combined / globalPeak);
    const shaped = norm < 0.055 ? 0.03 : Math.pow(norm, 0.78);
    out[i] = Math.max(6, Math.min(255, Math.round(shaped * 255)));
  }
  return out;
}

export function resampleBytesToBarCount(
  raw: Uint8Array | undefined,
  targetCount: number
): number[] {
  const source =
    raw && raw.length > 0 ? Array.from(raw) : FALLBACK_WAVEFORM_BARS;
  const out: number[] = [];
  for (let i = 0; i < targetCount; i++) {
    const pos = (i * (source.length - 1)) / Math.max(1, targetCount - 1);
    const lo = Math.floor(pos);
    const hi = Math.min(source.length - 1, lo + 1);
    const frac = pos - lo;
    const interp = source[lo] * (1 - frac) + source[hi] * frac;
    out.push(interp / 255);
  }
  return out;
}

export function concatUint8Arrays(a: Uint8Array, b: Uint8Array): Uint8Array {
  if (a.length === 0) return b;
  if (b.length === 0) return a;
  const merged = new Uint8Array(a.length + b.length);
  merged.set(a, 0);
  merged.set(b, a.length);
  return merged;
}
