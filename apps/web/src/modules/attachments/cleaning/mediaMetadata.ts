import {
  ADTS,
  AdtsOutputFormat,
  BlobSource,
  BufferTarget,
  Conversion,
  FLAC,
  FlacOutputFormat,
  Input,
  MATROSKA,
  MP3,
  MP4,
  MkvOutputFormat,
  MovOutputFormat,
  Mp3OutputFormat,
  Mp4OutputFormat,
  OGG,
  OggOutputFormat,
  Output,
  QTFF,
  WAVE,
  WEBM,
  WavOutputFormat,
  WebMOutputFormat,
  type AudioSource,
  type AudioTrackMetadata,
  type InputFormat,
  type OutputFormat,
  type VideoSource,
  type VideoTrackMetadata,
} from "mediabunny";

/** Чем снимают телефоны и записывают экран. Список короткий, чтобы страница не росла. */
export const VIDEO_FORMATS = [MP4, QTFF, WEBM, MATROSKA];
const SOUND_FORMATS = [MP3, WAVE, OGG, FLAC, ADTS];
/** Ни названий, ни авторов. Без `null` библиотека сама записала бы время отправки. */
export const NO_TAGS = { creationTime: null };
const IN_MEMORY = { fastStart: "in-memory" as const };

/** Файл без названий дорожек: программы записи пишут туда устройство или имя человека. */
export class NamelessOutput extends Output<OutputFormat, BufferTarget> {
  override addVideoTrack(source: VideoSource, metadata?: VideoTrackMetadata) {
    return super.addVideoTrack(source, { ...metadata, name: undefined });
  }

  override addAudioTrack(source: AudioSource, metadata?: AudioTrackMetadata) {
    return super.addAudioTrack(source, { ...metadata, name: undefined });
  }
}

/** Новый файл того же вида, что исходный. */
function sameFormat(container: InputFormat): OutputFormat | null {
  switch (container) {
    case QTFF:
      return new MovOutputFormat(IN_MEMORY);
    case MP4:
      return new Mp4OutputFormat(IN_MEMORY);
    case WEBM:
      return new WebMOutputFormat();
    case MATROSKA:
      return new MkvOutputFormat();
    case MP3:
      return new Mp3OutputFormat();
    case WAVE:
      return new WavOutputFormat();
    case OGG:
      return new OggOutputFormat();
    case FLAC:
      return new FlacOutputFormat();
    case ADTS:
      return new AdtsOutputFormat();
    default:
      return null;
  }
}

/**
 * Переносит картинку и звук без пережатия в новый файл: названия, авторы, обложки, место и
 * время записи остаются в старом. `null`: файл не пересобрать.
 */
export async function cleanMedia(bytes: Uint8Array): Promise<Uint8Array | null> {
  const input = new Input({
    source: new BlobSource(new Blob([bytes as BlobPart])),
    formats: [...VIDEO_FORMATS, ...SOUND_FORMATS],
  });
  try {
    const format = sameFormat(await input.getFormat());
    if (!format) return null;
    const video = await input.getPrimaryVideoTrack();
    const sound = await input.getPrimaryAudioTrack();
    const target = new BufferTarget();
    const conversion = await Conversion.init({
      input,
      output: new NamelessOutput({ format, target }),
      copy: { mode: "forced", shiftTolerance: Infinity },
      tags: NO_TAGS,
      showWarnings: false,
    });
    const used = conversion.utilizedTracks;
    const isComplete = [video, sound].every((track) => !track || used.includes(track));
    if (!conversion.isValid || !isComplete || (!video && !sound)) return null;
    await conversion.execute();
    return target.buffer && new Uint8Array(target.buffer);
  } catch {
    return null;
  } finally {
    input.dispose();
  }
}
