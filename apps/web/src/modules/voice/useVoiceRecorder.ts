import { useCallback, useEffect, useRef, useState } from "react";
import { sendMessage } from "../../lib/chatApi";
import { discardMedia } from "../../lib/e2ee/media";
import { errorText } from "../../lib/errors";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { createPendingMessage, replyFields } from "../messaging/messageList";
import type { MessageSending } from "../messaging/useMessageSending";
import { quantizeWaveformTo64Bars, type LiveWaveformSample } from "./voiceFormatters";
import { VoiceRecordingSession } from "./voiceRecordingSession";

const VOICE_TEXT = "Голосовое сообщение";

export interface UseVoiceRecorderParams {
  activeUsername: string;
  selectedPeer: string;
  replyingToMessage: ClientDecryptedMessageItem | null;
  sending: MessageSending;
  onStopAnyPlayback: () => void;
  onClearEditing: () => void;
  onClearReplying: () => void;
  onSendRecordingSignal: (peer: string) => void;
  onRegisterLocalBlobUrl: (mediaId: string, blobUrl: string) => void;
  onError: (message: string) => void;
}

function microphoneErrorText(err: unknown): string {
  const name = err instanceof DOMException ? err.name : "";
  if (name === "NotAllowedError") return "Разрешите доступ к микрофону в настройках браузера";
  if (name === "NotFoundError") return "Микрофон не найден";
  return "Не удалось начать запись";
}

export function useVoiceRecorder({
  activeUsername,
  selectedPeer,
  replyingToMessage,
  sending,
  onStopAnyPlayback,
  onClearEditing,
  onClearReplying,
  onSendRecordingSignal,
  onRegisterLocalBlobUrl,
  onError,
}: UseVoiceRecorderParams) {
  const [voiceRecorderState, setVoiceRecorderState] = useState<
    "idle" | "recording" | "paused"
  >("idle");
  const [voiceElapsedMs, setVoiceElapsedMs] = useState(0);
  const [voicePreviewUrl, setVoicePreviewUrl] = useState<string | null>(null);

  const selectedPeerRef = useRef(selectedPeer);
  const sessionRef = useRef<VoiceRecordingSession | null>(null);
  const isStartingRef = useRef(false);
  const voiceLiveSamplesRef = useRef<LiveWaveformSample[]>([]);
  selectedPeerRef.current = selectedPeer;

  useEffect(
    () => () => {
      if (voicePreviewUrl) URL.revokeObjectURL(voicePreviewUrl);
    },
    [voicePreviewUrl],
  );

  const resetRecorder = useCallback(() => {
    sessionRef.current = null;
    voiceLiveSamplesRef.current = [];
    setVoicePreviewUrl(null);
    setVoiceRecorderState("idle");
    setVoiceElapsedMs(0);
  }, []);

  const cancelVoiceRecording = useCallback(() => {
    const session = sessionRef.current;
    if (!session) return;
    resetRecorder();
    if (session.abort()) discardMedia(session.media.mediaId);
  }, [resetRecorder]);

  // Уход в другой чат или закрытие окна прерывает запись
  useEffect(() => cancelVoiceRecording, [selectedPeer, cancelVoiceRecording]);

  const handleStartVoiceRecording = async () => {
    const peer = selectedPeerRef.current;
    if (!peer || sessionRef.current || isStartingRef.current) return;
    if (!navigator.mediaDevices?.getUserMedia) {
      onError("Запись голоса доступна только по HTTPS");
      return;
    }
    onStopAnyPlayback();
    onClearEditing();
    isStartingRef.current = true;
    try {
      const session = await VoiceRecordingSession.start(peer, {
        onElapsed: setVoiceElapsedMs,
        onSignal: onSendRecordingSignal,
      });
      if (selectedPeerRef.current !== peer) {
        session.abort();
        return;
      }
      sessionRef.current = session;
      voiceLiveSamplesRef.current = session.samples;
      setVoiceElapsedMs(0);
      setVoiceRecorderState("recording");
    } catch (err) {
      onError(microphoneErrorText(err));
    } finally {
      isStartingRef.current = false;
    }
  };

  const handlePauseVoiceRecording = async () => {
    const session = sessionRef.current;
    if (session?.state !== "recording") return;
    setVoiceRecorderState("paused");
    const blob = await session.pause();
    setVoiceElapsedMs(session.elapsedMs);
    if (blob && sessionRef.current === session && session.isPaused()) {
      setVoicePreviewUrl(URL.createObjectURL(blob));
    }
  };

  const handleResumeVoiceRecording = () => {
    const session = sessionRef.current;
    if (!session?.isPaused()) return;
    setVoicePreviewUrl(null);
    session.resume();
    setVoiceRecorderState("recording");
  };

  const handleSendVoiceRecording = async () => {
    const session = sessionRef.current;
    if (!session) return;
    const reply = replyingToMessage;
    sessionRef.current = null;
    const recording = await session.finish();
    if (!sessionRef.current) resetRecorder();
    if (!recording) {
      onError("Микрофон не записал звук");
      return;
    }

    onClearReplying();
    onRegisterLocalBlobUrl(session.media.mediaId, URL.createObjectURL(recording.blob));
    const voice = {
      voice_media_id: session.media.mediaId,
      voice_media_key: session.media.mediaKey,
      voice_duration_ms: recording.durationMs,
      voice_mime_type: session.mimeType,
      voice_total_chunks: recording.totalChunks,
      voice_total_bytes: recording.totalBytes,
      voice_waveform: quantizeWaveformTo64Bars(recording.samples),
    };
    const pending = createPendingMessage(activeUsername, reply, {
      decrypted_text: VOICE_TEXT,
      ...voice,
    });
    sending.beginSending(session.peer, pending);

    try {
      await session.uploaded();
      if (sending.isCancelled(pending.message_id)) {
        discardMedia(session.media.mediaId);
        return;
      }
      const sentId = await sendMessage(session.peer, {
        decrypted_text: VOICE_TEXT,
        ...replyFields(reply),
        ...voice,
      });
      void sending.finishSending(session.peer, pending.message_id, sentId);
    } catch (err) {
      discardMedia(session.media.mediaId);
      sending.failSending(
        session.peer,
        pending.message_id,
        errorText(err, "Не удалось отправить голосовое сообщение"),
      );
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
