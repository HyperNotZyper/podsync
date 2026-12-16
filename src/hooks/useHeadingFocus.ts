import { useEffect, useRef } from "react";

export function useHeadingFocus(ready = true) {
  const headingRef = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    if (ready) headingRef.current?.focus({ preventScroll: true });
  }, [ready]);

  return headingRef;
}
