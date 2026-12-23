import { useCallback, useEffect, useRef, useState } from "react";
import {
  callClientWireProtobuf,
  ClientWireOp,
  type ClientDecryptedMessageItem,
} from "../../lib/protoWire";
import { createPendingMessage, replyFields } from "../messaging/messageList";
import type { MessageSending } from "../messaging/useRealtimeChatSync";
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

  const discardUpload = useCallback(
    (session: VoiceRecordingSession) => {
      void callClientWireProtobuf({
        op: ClientWireOp.DiscardVoiceUpload,
        caller_username: activeUsername,
        peer_username: session.peer,
        voice_media_id: session.mediaId,
      });
    },
    [activeUsername],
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
    if (session.abort()) discardUpload(session);
  }, [discardUpload, resetRecorder]);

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
      const session = await VoiceRecordingSession.start(activeUsername, peer, {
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
    onRegisterLocalBlobUrl(session.mediaId, URL.createObjectURL(recording.blob));
    const voice = {
      voice_media_id: session.mediaId,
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
      const resp = await callClientWireProtobuf({
        op: ClientWireOp.SendChatMessage,
        caller_username: activeUsername,
        peer_username: session.peer,
        plaintext_message: VOICE_TEXT,
        ...replyFields(reply),
        ...voice,
      });
      if (!resp.ok) throw new Error(resp.error_message);
      sending.finishSending(session.peer, pending.message_id_short);
    } catch (err) {
      discardUpload(session);
      const reason = err instanceof Error ? err.message : "";
      sending.failSending(
        session.peer,
        pending.message_id_short,
        reason || "Не удалось отправить голосовое сообщение",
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
