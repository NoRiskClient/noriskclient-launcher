import { useEffect, useState } from "react";
import { isMobile } from "../lib/platform";

const isActive = () => (isMobile ? !document.hidden : !document.hidden && document.hasFocus());

export function useWindowFocus(): boolean {
  const [isWindowFocused, setIsWindowFocused] = useState<boolean>(true);

  useEffect(() => {
    setIsWindowFocused(isActive());

    const handleFocus = () => setIsWindowFocused(true);
    const handleBlur = () => setIsWindowFocused(isMobile && !document.hidden);
    const handleVisibilityChange = () => setIsWindowFocused(isActive());

    window.addEventListener("focus", handleFocus);
    window.addEventListener("blur", handleBlur);
    document.addEventListener("visibilitychange", handleVisibilityChange);

    return () => {
      window.removeEventListener("focus", handleFocus);
      window.removeEventListener("blur", handleBlur);
      document.removeEventListener("visibilitychange", handleVisibilityChange);
    };
  }, []);

  return isWindowFocused;
}
