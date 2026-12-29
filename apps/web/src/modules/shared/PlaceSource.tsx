import React from "react";

/** Ссылка на владельца базы городов: без неё показывать место нельзя. */
export const PlaceSource: React.FC<{ site: string }> = ({ site }) => (
  <p className="px-1 text-[12px] leading-4 text-zinc-500">
    Место определено примерно, по данным{" "}
    <a
      href={`https://${site}`}
      target="_blank"
      rel="noopener noreferrer"
      className="underline underline-offset-2"
    >
      {site}
    </a>
  </p>
);
