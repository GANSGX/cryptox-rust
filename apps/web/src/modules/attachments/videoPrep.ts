import {
  BlobSource,
  BufferTarget,
  CanvasSink,
  Conversion,
  Input,
  MATROSKA,
  MP4,
  MkvOutputFormat,
  MovOutputFormat,
  Mp4OutputFormat,
  Output,
  QTFF,
  Quality,
  WEBM,
  WebMOutputFormat,
  canEncodeAudio,
  type AudioCodec,
  type AudioSource,
  type AudioTrackMetadata,
  type InputFormat,
  type InputVideoTrack,
  type IsobmffOutputFormat,
  type VideoSource,
  type VideoTrackMetadata,
} from "mediabunny";
import { ATTACHMENT_MAX_BYTES } from "../../lib/e2ee/media";
import { ClientError } from "../../lib/errors";
import { renderJpeg, type PreparedMedia } from "./photoPrep";

/** Видео крупнее или тяжелее уменьшается, иначе ролик с телефона не прошел бы предел размера. */
const COPIED_MAX_SIDE = 1920;
const COPIED_MAX_BITS_PER_SECOND = 8_000_000;
const SHRUNK_MAX_SIDE = 1280;
const SHRUNK_BITS_PER_SECOND = 2_500_000;
/** Ниже этого картинка разваливается: такое видео не поместится в предел размера. */
const MIN_BITS_PER_SECOND = 500_000;
const AUDIO_BITS_PER_SECOND = 128_000;
/** Запас на служебные данные и неточность сжатия. */
const TARGET_BYTES = ATTACHMENT_MAX_BYTES * 0.88;
/** Чем снимают телефоны и записывают экран. Список короткий, чтобы страница не росла. */
const FORMATS = [MP4, QTFF, WEBM, MATROSKA];
const IN_MEMORY = { fastStart: "in-memory" as const };
const COPIED_AUDIO = new Set<AudioCodec>(["aac", "mp3"]);

const POSTER_MAX_SIDE = 320;
/** Кадр едет внутри сообщения, а оно ограничено 60 КБ. */
const POSTER_MAX_BYTES = 24_000;

/** Короткое видео без звука ведет себя как гифка. */
const ANIMATION_MAX_MS = 60_000;
export const ANIMATION_MAX_BYTES = 10 * 1024 * 1024;

export interface VideoInfo {
  width: number;
  height: number;
  durationMs: number;
  posterJpeg: Uint8Array;
  hasSound: boolean;
}

export type VideoCheck =
  | { status: "ready"; info: VideoInfo }
  /** Ролик не уместить в предел размера даже со сжатием. */
  | { status: "too_long" }
  /** Браузер не умеет его читать или пересобрать. */
  | { status: "unsupported" };

function openVideo(file: Blob): Input {
  return new Input({ source: new BlobSource(file), formats: FORMATS });
}

/** Сколько бит в секунду можно потратить на картинку. `null`: сжимать не нужно. */
export function chooseVideoBitrate(
  bytes: number,
  durationSec: number,
  maxSide: number,
): number | null {
  const current = (bytes * 8) / durationSec;
  const isLight = bytes <= TARGET_BYTES && current <= COPIED_MAX_BITS_PER_SECOND;
  if (isLight && maxSide <= COPIED_MAX_SIDE) return null;
  const affordable = (TARGET_BYTES * 8) / durationSec - AUDIO_BITS_PER_SECOND;
  return Math.floor(Math.min(SHRUNK_BITS_PER_SECOND, current, affordable));
}

/** Размер кадра со сторонами, кратными двум: другие H.264 не принимает. */
function shrunkSize(width: number, height: number): { width: number; height: number } {
  const scale = Math.min(1, SHRUNK_MAX_SIDE / Math.max(width, height));
  const even = (side: number) => Math.max(2, Math.round((side * scale) / 2) * 2);
  return { width: even(width), height: even(height) };
}

/** Файл без названий дорожек: программы записи пишут туда устройство или имя человека. */
class NamelessOutput extends Output<IsobmffOutputFormat | MkvOutputFormat, BufferTarget> {
  override addVideoTrack(source: VideoSource, metadata?: VideoTrackMetadata) {
    return super.addVideoTrack(source, { ...metadata, name: undefined });
  }

  override addAudioTrack(source: AudioSource, metadata?: AudioTrackMetadata) {
    return super.addAudioTrack(source, { ...metadata, name: undefined });
  }
}

interface VideoPlan {
  conversion: Conversion;
  target: BufferTarget;
  track: InputVideoTrack;
  width: number;
  height: number;
  durationSec: number;
  hasSound: boolean;
}

/** Готовит пересборку в MP4. В новый файл попадают только картинка и звук. */
async function planConversion(
  input: Input,
  bytes: number,
): Promise<VideoPlan | "too_long" | "unsupported"> {
  const track = await input.getPrimaryVideoTrack();
  if (!track || !(await track.canDecode())) return "unsupported";
  const sound = await input.getPrimaryAudioTrack();
  const durationSec = await input.computeDuration();
  if (!(durationSec > 0)) return "unsupported";
  const width = await track.getDisplayWidth();
  const height = await track.getDisplayHeight();

  const bitrate = chooseVideoBitrate(bytes, durationSec, Math.max(width, height));
  if (bitrate !== null && bitrate < MIN_BITS_PER_SECOND && bytes > TARGET_BYTES) return "too_long";
  const size = bitrate === null ? { width, height } : shrunkSize(width, height);

  const soundCodec = sound ? await sound.getCodec() : null;
  const isSoundCopied = soundCodec !== null && COPIED_AUDIO.has(soundCodec);
  const newSoundCodec: AudioCodec = (await canEncodeAudio("aac")) ? "aac" : "opus";

  const target = new BufferTarget();
  const conversion = await Conversion.init({
    input,
    output: new NamelessOutput({ format: new Mp4OutputFormat(IN_MEMORY), target }),
    tracks: "primary",
    // H.264 играет в любом браузере и на любом телефоне
    video:
      bitrate === null
        ? { codec: "avc" }
        : { codec: "avc", ...size, fit: "fill", quality: new Quality({ bitrate }), forceTranscode: true },
    audio: isSoundCopied
      ? {}
      : { codec: newSoundCodec, quality: new Quality({ bitrate: AUDIO_BITS_PER_SECOND }) },
    tags: {},
    showWarnings: false,
  });
  const used = conversion.utilizedTracks;
  const isComplete = used.includes(track) && (!sound || used.includes(sound));
  if (!conversion.isValid || !isComplete) return "unsupported";
  return { conversion, target, track, ...size, durationSec, hasSound: sound !== null };
}

/** Кадр для показа до загрузки. Самое начало часто черное, поэтому берется чуть дальше. */
async function takePoster(track: InputVideoTrack, durationSec: number): Promise<Uint8Array> {
  const start = await track.getFirstTimestamp();
  const sink = new CanvasSink(track, { width: POSTER_MAX_SIDE });
  const frame =
    (await sink.getCanvas(start + Math.min(1, durationSec / 4))) ?? (await sink.getCanvas(start));
  if (!frame) return new Uint8Array(0);
  for (const quality of [0.7, 0.5, 0.3]) {
    const { blob } = await renderJpeg(frame.canvas, POSTER_MAX_SIDE, quality);
    if (blob.size <= POSTER_MAX_BYTES) return new Uint8Array(await blob.arrayBuffer());
  }
  return new Uint8Array(0);
}

export async function inspectVideo(file: File): Promise<VideoCheck> {
  const input = openVideo(file);
  try {
    const plan = await planConversion(input, file.size);
    if (typeof plan === "string") return { status: plan };
    const info: VideoInfo = {
      width: plan.width,
      height: plan.height,
      durationMs: Math.round(plan.durationSec * 1000),
      posterJpeg: await takePoster(plan.track, plan.durationSec),
      hasSound: plan.hasSound,
    };
    return { status: "ready", info };
  } catch {
    return { status: "unsupported" };
  } finally {
    input.dispose();
  }
}

/** Новый файл того же вида, что исходный. */
function sameFormat(container: InputFormat): IsobmffOutputFormat | MkvOutputFormat {
  if (container === QTFF) return new MovOutputFormat(IN_MEMORY);
  if (container === MP4) return new Mp4OutputFormat(IN_MEMORY);
  return container === WEBM ? new WebMOutputFormat() : new MkvOutputFormat();
}

/**
 * Видео, которое этот браузер не умеет показывать, например HEVC с iPhone. Картинка и звук
 * переносятся без изменений, скрытые данные нет. `null`: такой файл не пересобрать.
 */
export async function cleanUnplayableVideo(file: File): Promise<File | null> {
  const input = openVideo(file);
  try {
    const format = sameFormat(await input.getFormat());
    const track = await input.getPrimaryVideoTrack();
    const sound = await input.getPrimaryAudioTrack();
    const target = new BufferTarget();
    const conversion = await Conversion.init({
      input,
      output: new NamelessOutput({ format, target }),
      copy: { mode: "forced", shiftTolerance: Infinity },
      tags: {},
      showWarnings: false,
    });
    const used = conversion.utilizedTracks;
    const isComplete = track && used.includes(track) && (!sound || used.includes(sound));
    if (!conversion.isValid || !isComplete) return null;
    await conversion.execute();
    return target.buffer && new File([target.buffer], file.name, { type: file.type });
  } catch {
    return null;
  } finally {
    input.dispose();
  }
}

export function isAnimation(info: VideoInfo, bytes: number): boolean {
  return !info.hasSound && info.durationMs <= ANIMATION_MAX_MS && bytes <= ANIMATION_MAX_BYTES;
}

/** Пересобирает видео в MP4 без скрытых данных, при необходимости сжимает. */
export async function prepareVideo(
  file: File,
  onProgress: (ratio: number) => void,
): Promise<PreparedMedia> {
  const input = openVideo(file);
  try {
    const plan = await planConversion(input, file.size);
    if (typeof plan === "string") throw new ClientError("Не удалось обработать видео");
    plan.conversion.onProgress = onProgress;
    await plan.conversion.execute();
    const bytes = plan.target.buffer;
    if (!bytes) throw new ClientError("Не удалось обработать видео");
    if (bytes.byteLength > ATTACHMENT_MAX_BYTES) {
      throw new ClientError("Видео больше 50 МБ даже после сжатия");
    }
    return {
      file: new File([bytes], "video.mp4", { type: "video/mp4" }),
      width: plan.width,
      height: plan.height,
    };
  } finally {
    input.dispose();
  }
}
