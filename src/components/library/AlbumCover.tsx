import React from "react";
import { useCoverImage } from "../../lib/covers";
import type { CoverSource } from "../../lib/types";

/** A rounded cover that loads once it scrolls into view. */
export function AlbumCover({
  source,
  size = 48,
  preview = 96,
}: {
  source: CoverSource | null;
  size?: number;
  preview?: number;
}) {
  const ref = React.useRef<HTMLSpanElement>(null);
  const [visible, setVisible] = React.useState(typeof IntersectionObserver === "undefined");
  React.useEffect(() => {
    const node = ref.current;
    if (visible || !node) return;
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry?.isIntersecting) {
          setVisible(true);
          observer.disconnect();
        }
      },
      { rootMargin: "200px" },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [visible]);
  const url = useCoverImage(source, preview, visible);
  return (
    <span
      ref={ref}
      className="album-cover"
      style={{ width: size, height: size }}
      aria-hidden="true"
    >
      {url ? (
        <img src={url} alt="" className="size-full object-cover" draggable={false} />
      ) : (
        <svg
          className="size-1/2"
          viewBox="0 0 24 24"
          fill="none"
          stroke="#c8cbd0"
          strokeWidth="1.6"
          aria-hidden="true"
        >
          <path d="M9 18V5l11-2v13" />
          <circle cx="6" cy="18" r="3" />
          <circle cx="17" cy="16" r="3" />
        </svg>
      )}
    </span>
  );
}
