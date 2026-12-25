import React from "react";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { isVisualMedia } from "../messaging/chatFormatters";
import { DocumentBubble } from "./DocumentBubble";
import { MediaBubble } from "./MediaBubble";
import type { LightboxState } from "./MediaLightbox";

export interface AttachmentBubbleProps {
  message: ClientDecryptedMessageItem;
  peerUsername: string;
  isMine: boolean;
  isDark: boolean;
  uploadRatio?: number;
}

export interface AttachmentBubbleContentProps extends AttachmentBubbleProps {
  onOpenLightbox: (state: LightboxState) => void;
}

export const AttachmentBubbleContent: React.FC<AttachmentBubbleContentProps> = ({
  onOpenLightbox,
  ...bubble
}) =>
  isVisualMedia(bubble.message) ? (
    <MediaBubble {...bubble} onOpenLightbox={onOpenLightbox} />
  ) : (
    <DocumentBubble {...bubble} />
  );
