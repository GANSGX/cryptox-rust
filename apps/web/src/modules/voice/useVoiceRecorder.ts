import { useCallback, useEffect, useRef, useState } from "react";
import {
  callClientWireProtobuf,
  ClientWireOp,
  generateVoiceMediaIdHex,
  VOICE_CHUNK_SIZE_BYTES,
  type ClientDecryptedMessageItem,
} from "../../lib/protoWire";
import {
  concatUint8Arrays,
  formatVoiceDurationShort,
  LIVE_SAMPLE_INTERVAL_MS,
  pickSupportedVoiceMimeType,
  quantizeWaveformTo64Bars,
  type LiveWaveformSample,
} from "./voiceFormatters";

interface ActiveVoiceRecordingSession {
  mediaId: string;
  peer: string;
  mimeType: string;
  stream: MediaStream;
  audioCtx: AudioContext;
  analyser: AnalyserNode;
  recorder: MediaRecorder;
  rawChunks: Uint8Array[];
  pendingQueue: Uint8Array;
  nextChunkIndex: number;
  uploadChain: Promise<void>;
  accumulatedMs: number;
  segmentStartPerfMs: number;
  rawWaveformSamples: LiveWaveformSample[];
  smoothedAmp: number;
  rafId: number;
  lastBarSamplePerfMs: number;
  lastWsSignalMs: number;
  aborted: boolean;
}

export interface UseVoiceRecorderParams {
  activeUsername: string;
  selectedPeer: string;
  replyingToMessage: ClientDecryptedMessageItem | null;
  formatMessageSummaryLabel: (msg: ClientDecryptedMessageItem) => string;
  onStopAnyPlayback: () => void;
  onClearEditing: () => void;
  onClearReplying: () => void;
  onSendWsRecordingSignal: (peerUsername: string) => void;
  onRegisterLocalBlobUrl: (mediaId: string, blobUrl: string) => void;
  onOptimisticVoiceAppend: (
    peer: string,
    optimisticItem: ClientDecryptedMessageItem,
    summaryLabel: string,
    nowMs: number
  ) => void;
  onReloadPeerHistory: (peer: string) => void;
}

export function useVoiceRecorder({
  activeUsername,
  selectedPeer,
  replyingToMessage,
  formatMessageSummaryLabel,
  onStopAnyPlayback,
  onClearEditing,
  onClearReplying,
  onSendWsRecordingSignal,
  onRegisterLocalBlobUrl,
  onOptimisticVoiceAppend,
  onReloadPeerHistory,
}: UseVoiceRecorderParams) {
  const [voiceRecorderState, setVoiceRecorderState] = useState<
    "idle" | "recording" | "paused"
  >("idle");
  const [voiceElapsedMs, setVoiceElapsedMs] = useState<number>(0);
  const [voicePreviewUrl, setVoicePreviewUrl] = useState<string | null>(null);

  const activeUserRef = useRef<string>(activeUsername);
  const selectedPeerRef = useRef<string>(selectedPeer);
  const voiceRecordingSessionRef =
    useRef<ActiveVoiceRecordingSession | null>(null);
  const voiceLiveSamplesRef = useRef<LiveWaveformSample[]>([]);
  const voicePreviewUrlRef = useRef<string | null>(null);

  activeUserRef.current = activeUsername;
  selectedPeerRef.current = selectedPeer;

  const revokeVoicePreviewUrl = useCallback(() => {
    if (voicePreviewUrlRef.current) {
      URL.revokeObjectURL(voicePreviewUrlRef.current);
      voicePreviewUrlRef.current = null;
    }
    setVoicePreviewUrl(null);
  }, []);

  const teardownVoiceHardware = useCallback(
    (sess: ActiveVoiceRecordingSession | null) => {
      if (!sess) return;
      if (sess.rafId) {
        window.cancelAnimationFrame(sess.rafId);
      }
      sess.stream.getTracks().forEach((t) => t.stop());
      if (sess.audioCtx.state !== "closed") {
        void sess.audioCtx.close().catch(() => {});
      }
    },
    []
  );

  useEffect(() => {
    return () => {
      const activeRec = voiceRecordingSessionRef.current;
      if (activeRec) {
        activeRec.aborted = true;
        teardownVoiceHardware(activeRec);
      }
      revokeVoicePreviewUrl();
    };
  }, [revokeVoicePreviewUrl, teardownVoiceHardware]);

  const cancelVoiceRecording = useCallback(() => {
    const sess = voiceRecordingSessionRef.current;
    voiceRecordingSessionRef.current = null;
    voiceLiveSamplesRef.current = [];
    revokeVoicePreviewUrl();
    setVoiceRecorderState("idle");
    setVoiceElapsedMs(0);
    if (!sess) return;

    sess.aborted = true;
    try {
      if (sess.recorder.state !== "inactive") {
        sess.recorder.stop();
      }
    } catch {
      // Игнорируем
    }
    teardownVoiceHardware(sess);

    if (sess.nextChunkIndex > 0) {
      void callClientWireProtobuf({
        op: ClientWireOp.DiscardVoiceUpload,
        caller_username: activeUserRef.current,
        peer_username: sess.peer,
        voice_media_id: sess.mediaId,
      }).catch(() => {});
    }
  }, [revokeVoicePreviewUrl, teardownVoiceHardware]);

  useEffect(() => {
    if (voiceRecordingSessionRef.current) {
      cancelVoiceRecording();
    }
  }, [selectedPeer, cancelVoiceRecording]);

  const pumpPendingVoiceChunks = useCallback(
    (sess: ActiveVoiceRecordingSession, flushRemainder: boolean) => {
      while (
        !sess.aborted &&
        (sess.pendingQueue.length >= VOICE_CHUNK_SIZE_BYTES ||
          (flushRemainder && sess.pendingQueue.length > 0))
      ) {
        const takeLen = Math.min(
          VOICE_CHUNK_SIZE_BYTES,
          sess.pendingQueue.length
        );
        const slice = sess.pendingQueue.slice(0, takeLen);
        sess.pendingQueue = sess.pendingQueue.slice(takeLen);
        const chunkIdx = sess.nextChunkIndex;
        sess.nextChunkIndex += 1;

        sess.uploadChain = sess.uploadChain.then(async () => {
          if (sess.aborted) return;
          await callClientWireProtobuf({
            op: ClientWireOp.UploadVoiceChunk,
            caller_username: activeUserRef.current,
            peer_username: sess.peer,
            voice_media_id: sess.mediaId,
            voice_chunk_index: chunkIdx,
            voice_chunk_data: slice,
          });
        });
      }
    },
    []
  );

  const startVoiceWaveformLoop = useCallback(
    (sess: ActiveVoiceRecordingSession) => {
      const timeDomainBuf = new Uint8Array(sess.analyser.fftSize);
      const tick = () => {
        if (
          sess.aborted ||
          voiceRecordingSessionRef.current?.mediaId !== sess.mediaId
        ) {
          return;
        }
        const nowPerf = performance.now();
        if (sess.recorder.state === "recording") {
          const totalMs =
            sess.accumulatedMs + (nowPerf - sess.segmentStartPerfMs);
          setVoiceElapsedMs(totalMs);

          if (nowPerf - sess.lastBarSamplePerfMs >= LIVE_SAMPLE_INTERVAL_MS) {
            sess.lastBarSamplePerfMs = nowPerf;
            sess.analyser.getByteTimeDomainData(timeDomainBuf);
            let sumSq = 0;
            let peak = 0;
            for (let i = 0; i < timeDomainBuf.length; i++) {
              const centered = (timeDomainBuf[i] - 128) / 128;
              const abs = Math.abs(centered);
              sumSq += centered * centered;
              if (abs > peak) peak = abs;
            }
            const rms = Math.sqrt(sumSq / timeDomainBuf.length);
            const rawTarget = Math.min(1, rms * 2.5 + peak * 0.58);
            const alpha = rawTarget > sess.smoothedAmp ? 0.62 : 0.34;
            sess.smoothedAmp =
              sess.smoothedAmp + alpha * (rawTarget - sess.smoothedAmp);

            sess.rawWaveformSamples.push({
              amp: sess.smoothedAmp,
              bornPerfMs: nowPerf,
            });
            voiceLiveSamplesRef.current = sess.rawWaveformSamples;
          }

          const nowWall = Date.now();
          if (nowWall - sess.lastWsSignalMs >= 1600) {
            sess.lastWsSignalMs = nowWall;
            onSendWsRecordingSignal(sess.peer);
          }
        }
        sess.rafId = window.requestAnimationFrame(tick);
      };
      sess.rafId = window.requestAnimationFrame(tick);
    },
    [onSendWsRecordingSignal]
  );

  const handleStartVoiceRecording = async () => {
    const peer = selectedPeerRef.current;
    if (!peer || !navigator.mediaDevices?.getUserMedia) return;

    onStopAnyPlayback();
    onClearEditing();

    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: {
          echoCancellation: true,
          noiseSuppression: true,
          autoGainControl: true,
        },
      });
      const mimeType = pickSupportedVoiceMimeType();
      const audioCtx = new AudioContext();
      const sourceNode = audioCtx.createMediaStreamSource(stream);
      const analyser = audioCtx.createAnalyser();
      analyser.fftSize = 256;
      analyser.smoothingTimeConstant = 0.5;
      sourceNode.connect(analyser);

      const recorder = mimeType
        ? new MediaRecorder(stream, {
            mimeType,
            audioBitsPerSecond: 48_000,
          })
        : new MediaRecorder(stream);

      const nowPerf = performance.now();
      const sess: ActiveVoiceRecordingSession = {
        mediaId: generateVoiceMediaIdHex(),
        peer,
        mimeType: recorder.mimeType || mimeType || "audio/webm",
        stream,
        audioCtx,
        analyser,
        recorder,
        rawChunks: [],
        pendingQueue: new Uint8Array(0),
        nextChunkIndex: 0,
        uploadChain: Promise.resolve(),
        accumulatedMs: 0,
        segmentStartPerfMs: nowPerf,
        rawWaveformSamples: [],
        smoothedAmp: 0,
        rafId: 0,
        lastBarSamplePerfMs: nowPerf,
        lastWsSignalMs: Date.now(),
        aborted: false,
      };

      recorder.ondataavailable = (ev: BlobEvent) => {
        if (sess.aborted || ev.data.size === 0) return;
        void ev.data.arrayBuffer().then((buf) => {
          if (sess.aborted) return;
          const arr = new Uint8Array(buf);
          sess.rawChunks.push(arr);
          sess.pendingQueue = concatUint8Arrays(sess.pendingQueue, arr);
          pumpPendingVoiceChunks(sess, false);
        });
      };

      voiceRecordingSessionRef.current = sess;
      voiceLiveSamplesRef.current = sess.rawWaveformSamples;
      revokeVoicePreviewUrl();
      setVoiceElapsedMs(0);
      setVoiceRecorderState("recording");

      recorder.start(250);
      onSendWsRecordingSignal(peer);
      startVoiceWaveformLoop(sess);
    } catch {
      // Доступ к микрофону отклонён или устройство отсутствует
    }
  };

  const handlePauseVoiceRecording = () => {
    const sess = voiceRecordingSessionRef.current;
    if (!sess || sess.recorder.state !== "recording") return;
    sess.accumulatedMs += performance.now() - sess.segmentStartPerfMs;
    setVoiceElapsedMs(sess.accumulatedMs);
    sess.recorder.requestData();
    sess.recorder.pause();
    setVoiceRecorderState("paused");

    window.setTimeout(() => {
      if (sess.aborted || sess.rawChunks.length === 0) return;
      revokeVoicePreviewUrl();
      const blob = new Blob(sess.rawChunks as BlobPart[], {
        type: sess.mimeType,
      });
      const url = URL.createObjectURL(blob);
      voicePreviewUrlRef.current = url;
      setVoicePreviewUrl(url);
    }, 90);
  };

  const handleResumeVoiceRecording = () => {
    const sess = voiceRecordingSessionRef.current;
    if (!sess || sess.recorder.state !== "paused") return;
    revokeVoicePreviewUrl();
    sess.segmentStartPerfMs = performance.now();
    sess.recorder.resume();
    setVoiceRecorderState("recording");
    onSendWsRecordingSignal(sess.peer);
  };

  const handleSendVoiceRecording = async () => {
    const sess = voiceRecordingSessionRef.current;
    if (!sess) return;
    voiceRecordingSessionRef.current = null;

    const finalElapsedMs =
      sess.recorder.state === "recording"
        ? sess.accumulatedMs + (performance.now() - sess.segmentStartPerfMs)
        : sess.accumulatedMs;
    const durationMs = Math.max(400, Math.round(finalElapsedMs));

    const stopDone = new Promise<void>((resolve) => {
      if (sess.recorder.state === "inactive") {
        resolve();
        return;
      }
      sess.recorder.addEventListener("stop", () => resolve(), { once: true });
      sess.recorder.stop();
    });

    await stopDone;
    await new Promise<void>((r) => window.setTimeout(r, 45));
    teardownVoiceHardware(sess);
    revokeVoicePreviewUrl();

    const capturedSamples = [...sess.rawWaveformSamples];
    voiceLiveSamplesRef.current = [];
    setVoiceRecorderState("idle");
    setVoiceElapsedMs(0);

    let totalBytes = 0;
    for (const part of sess.rawChunks) {
      totalBytes += part.length;
    }
    if (totalBytes === 0) return;

    const fullBlob = new Blob(sess.rawChunks as BlobPart[], {
      type: sess.mimeType,
    });
    const localObjUrl = URL.createObjectURL(fullBlob);
    onRegisterLocalBlobUrl(sess.mediaId, localObjUrl);

    const waveform64 = quantizeWaveformTo64Bars(capturedSamples);
    pumpPendingVoiceChunks(sess, true);
    const totalChunks = Math.max(1, sess.nextChunkIndex);

    const peer = sess.peer;
    const nowMs = Date.now();
    const currentReply = replyingToMessage;
    onClearReplying();

    const replyIdShort = currentReply?.message_id_short ?? "";
    const replySender = currentReply?.sender_username ?? "";
    const replyText = currentReply
      ? formatMessageSummaryLabel(currentReply)
      : "";
    const summaryLabel = `🎤 Голосовое сообщение (${formatVoiceDurationShort(durationMs)})`;

    onOptimisticVoiceAppend(
      peer,
      {
        sender_username: activeUsername,
        ratchet_step: nowMs,
        message_id_short: `opt-${nowMs}`,
        timestamp_ms: nowMs,
        is_read_by_peer: false,
        decrypted_text: "🎤 Голосовое сообщение",
        wire_bytes_len: totalBytes,
        nonce_hex: "",
        ciphertext_hex: "",
        signature_hex_short: "",
        reply_to_message_id_short: replyIdShort,
        reply_to_sender: replySender,
        reply_to_text: replyText,
        is_edited: false,
        voice_media_id: sess.mediaId,
        voice_duration_ms: durationMs,
        voice_mime_type: sess.mimeType,
        voice_total_chunks: totalChunks,
        voice_total_bytes: totalBytes,
        voice_waveform: waveform64,
      },
      summaryLabel,
      nowMs
    );

    await sess.uploadChain;
    const resp = await callClientWireProtobuf({
      op: ClientWireOp.SendChatMessage,
      caller_username: activeUsername,
      peer_username: peer,
      plaintext_message: "🎤 Голосовое сообщение",
      reply_to_message_id_short: replyIdShort,
      reply_to_sender: replySender,
      reply_to_text: replyText,
      voice_media_id: sess.mediaId,
      voice_duration_ms: durationMs,
      voice_mime_type: sess.mimeType,
      voice_total_chunks: totalChunks,
      voice_total_bytes: totalBytes,
      voice_waveform: waveform64,
    });
    if (resp.ok) {
      onReloadPeerHistory(peer);
    }
  };

  return {
    voiceRecorderState,
    voiceElapsedMs,
    voicePreviewUrl,
    voiceLiveSamplesRef,
    cancelVoiceRecording,
    handleStartVoiceRecording,
    handlePauseVoiceRecording,
    handleResumeVoiceRecording,
    handleSendVoiceRecording,
  };
}
