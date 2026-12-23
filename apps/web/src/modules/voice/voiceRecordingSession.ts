import { uploadMediaChunk } from "../../lib/mediaUpload";
import { generateVoiceMediaIdHex, VOICE_CHUNK_SIZE_BYTES } from "../../lib/protoWire";
import {
  concatUint8Arrays,
  LIVE_SAMPLE_INTERVAL_MS,
  pickSupportedVoiceMimeType,
  type LiveWaveformSample,
} from "./voiceFormatters";

const RECORDER_SLICE_MS = 250;
const SIGNAL_INTERVAL_MS = 1_600;

export interface VoiceSessionEvents {
  onElapsed: (elapsedMs: number) => void;
  /** Пора напомнить собеседнику, что запись продолжается. */
  onSignal: (peer: string) => void;
}

export interface FinishedRecording {
  blob: Blob;
  totalBytes: number;
  totalChunks: number;
  durationMs: number;
  samples: LiveWaveformSample[];
}

function measureLoudness(analyser: AnalyserNode, buffer: Uint8Array<ArrayBuffer>): number {
  analyser.getByteTimeDomainData(buffer);
  let sumSquares = 0;
  let peak = 0;
  for (const raw of buffer) {
    const centered = (raw - 128) / 128;
    sumSquares += centered * centered;
    peak = Math.max(peak, Math.abs(centered));
  }
  const rms = Math.sqrt(sumSquares / buffer.length);
  return Math.min(1, rms * 2.5 + peak * 0.58);
}

/** Одна запись: микрофон, форма волны и загрузка частей прямо во время записи. */
export class VoiceRecordingSession {
  readonly mediaId = generateVoiceMediaIdHex();
  readonly samples: LiveWaveformSample[] = [];
  readonly mimeType: string;

  private readonly audioCtx = new AudioContext();
  private readonly analyser: AnalyserNode;
  private readonly recorder: MediaRecorder;
  private readonly parts: Uint8Array[] = [];
  private pendingBytes = new Uint8Array(0) as Uint8Array;
  private readChain: Promise<void> = Promise.resolve();
  private uploadChain: Promise<void> = Promise.resolve();
  private nextChunkIndex = 0;
  private accumulatedMs = 0;
  private segmentStart = performance.now();
  private lastSampleAt = 0;
  private lastSignalAt = 0;
  private loudness = 0;
  private rafId = 0;
  private isAborted = false;

  private constructor(
    private readonly caller: string,
    readonly peer: string,
    private readonly stream: MediaStream,
    private readonly events: VoiceSessionEvents,
  ) {
    this.analyser = this.audioCtx.createAnalyser();
    this.analyser.fftSize = 256;
    this.analyser.smoothingTimeConstant = 0.5;
    this.audioCtx.createMediaStreamSource(stream).connect(this.analyser);

    const mimeType = pickSupportedVoiceMimeType();
    this.recorder = mimeType
      ? new MediaRecorder(stream, { mimeType, audioBitsPerSecond: 48_000 })
      : new MediaRecorder(stream);
    this.mimeType = this.recorder.mimeType || mimeType || "audio/webm";
    this.recorder.ondataavailable = ({ data }) => this.acceptData(data);
    this.recorder.start(RECORDER_SLICE_MS);
    this.runMeter();
  }

  static async start(
    caller: string,
    peer: string,
    events: VoiceSessionEvents,
  ): Promise<VoiceRecordingSession> {
    const stream = await navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true },
    });
    try {
      return new VoiceRecordingSession(caller, peer, stream, events);
    } catch (err) {
      stream.getTracks().forEach((track) => track.stop());
      throw err;
    }
  }

  get state(): RecordingState {
    return this.recorder.state;
  }

  isPaused(): boolean {
    return this.recorder.state === "paused";
  }

  get elapsedMs(): number {
    const running = this.state === "recording" ? performance.now() - this.segmentStart : 0;
    return this.accumulatedMs + running;
  }

  /** Останавливает запись на паузу и возвращает записанное для прослушивания. */
  async pause(): Promise<Blob | null> {
    this.accumulatedMs = this.elapsedMs;
    const flushed = new Promise<void>((resolve) => {
      this.recorder.addEventListener("dataavailable", () => resolve(), { once: true });
    });
    this.recorder.requestData();
    this.recorder.pause();
    await flushed;
    await this.readChain;
    return this.parts.length > 0 && !this.isAborted ? this.toBlob() : null;
  }

  resume(): void {
    this.segmentStart = performance.now();
    this.recorder.resume();
  }

  /** Завершает запись. `null`: микрофон не дал ни байта. */
  async finish(): Promise<FinishedRecording | null> {
    const durationMs = Math.max(400, Math.round(this.elapsedMs));
    if (this.recorder.state !== "inactive") {
      const stopped = new Promise<void>((resolve) => {
        this.recorder.addEventListener("stop", () => resolve(), { once: true });
      });
      this.recorder.stop();
      await stopped;
    }
    await this.readChain;
    this.releaseHardware();
    const totalBytes = this.parts.reduce((sum, part) => sum + part.length, 0);
    if (totalBytes === 0) return null;
    this.queueUploads(true);
    return {
      blob: this.toBlob(),
      totalBytes,
      totalChunks: this.nextChunkIndex,
      durationMs,
      samples: [...this.samples],
    };
  }

  /** Ждет, пока сервер примет все части. Бросает ошибку, если загрузка не удалась. */
  uploaded(): Promise<void> {
    return this.uploadChain;
  }

  /** Отменяет запись. `true`: часть уже на сервере, ее надо удалить. */
  abort(): boolean {
    this.isAborted = true;
    if (this.recorder.state !== "inactive") this.recorder.stop();
    this.releaseHardware();
    return this.nextChunkIndex > 0;
  }

  private toBlob(): Blob {
    return new Blob(this.parts as BlobPart[], { type: this.mimeType });
  }

  private acceptData(data: Blob): void {
    if (this.isAborted || data.size === 0) return;
    // Части читаются строго по очереди, иначе звук мог бы склеиться в неверном порядке
    this.readChain = this.readChain.then(async () => {
      const bytes = new Uint8Array(await data.arrayBuffer());
      this.parts.push(bytes);
      this.pendingBytes = concatUint8Arrays(this.pendingBytes, bytes);
      this.queueUploads(false);
    });
  }

  private queueUploads(isLast: boolean): void {
    const minBytes = isLast ? 1 : VOICE_CHUNK_SIZE_BYTES;
    while (!this.isAborted && this.pendingBytes.length >= minBytes) {
      const chunk = this.pendingBytes.slice(0, VOICE_CHUNK_SIZE_BYTES);
      this.pendingBytes = this.pendingBytes.slice(chunk.length);
      const index = this.nextChunkIndex;
      this.nextChunkIndex += 1;
      this.uploadChain = this.uploadChain.then(async () => {
        if (this.isAborted) return;
        await uploadMediaChunk({
          caller_username: this.caller,
          peer_username: this.peer,
          voice_media_id: this.mediaId,
          voice_chunk_index: index,
          voice_chunk_data: chunk,
        });
      });
      // Ошибку увидит `uploaded`, до этого она не должна считаться необработанной
      this.uploadChain.catch(() => undefined);
    }
  }

  private runMeter(): void {
    const buffer = new Uint8Array(this.analyser.fftSize);
    const tick = (now: number) => {
      if (this.isAborted) return;
      if (this.state === "recording") {
        this.events.onElapsed(this.elapsedMs);
        if (now - this.lastSampleAt >= LIVE_SAMPLE_INTERVAL_MS) {
          this.lastSampleAt = now;
          const target = measureLoudness(this.analyser, buffer);
          this.loudness += (target > this.loudness ? 0.62 : 0.34) * (target - this.loudness);
          this.samples.push({ amp: this.loudness, bornPerfMs: performance.now() });
        }
        if (now - this.lastSignalAt >= SIGNAL_INTERVAL_MS) {
          this.lastSignalAt = now;
          this.events.onSignal(this.peer);
        }
      }
      this.rafId = window.requestAnimationFrame(tick);
    };
    this.rafId = window.requestAnimationFrame(tick);
  }

  private releaseHardware(): void {
    window.cancelAnimationFrame(this.rafId);
    this.stream.getTracks().forEach((track) => track.stop());
    if (this.audioCtx.state !== "closed") {
      this.audioCtx.close().catch(() => undefined);
    }
  }
}
