import React, { useEffect, useRef } from "react";

export interface LoopingVideoProps {
  url: string;
  label: string;
  className?: string;
}

/** Короткое видео без звука, играет по кругу как гифка. За пределами экрана стоит на паузе. */
export const LoopingVideo: React.FC<LoopingVideoProps> = ({ url, label, className }) => {
  const videoRef = useRef<HTMLVideoElement | null>(null);

  useEffect(() => {
    const video = videoRef.current;
    const wantsStill = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (!video || wantsStill) return;
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) {
        // Браузер вправе отказать, например при экономии заряда: останется первый кадр
        video.play().catch(() => undefined);
      } else {
        video.pause();
      }
    });
    observer.observe(video);
    return () => observer.disconnect();
  }, [url]);

  return (
    <video
      ref={videoRef}
      src={url}
      aria-label={label}
      loop
      muted
      playsInline
      className={className}
    />
  );
};
