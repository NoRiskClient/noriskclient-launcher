import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { McRealDesk } from "./desk/McRealDesk";

export function McRealOverlay({ onClose }: { onClose: () => void }) {
  const [shown, setShown] = useState(false);

  useEffect(() => {
    const frame = requestAnimationFrame(() => setShown(true));
    return () => cancelAnimationFrame(frame);
  }, []);

  return createPortal(
    <div
      className={`fixed inset-0 z-[900] flex items-center justify-center bg-black/70 backdrop-blur-md transition-opacity duration-200 ease-out ${shown ? "opacity-100" : "opacity-0"}`}
      onClick={onClose}
    >
      <div className={`flex h-full w-full items-center justify-center transition-transform duration-300 ease-out ${shown ? "scale-100" : "scale-[0.97]"}`}>
        <McRealDesk onClose={onClose} />
      </div>
    </div>,
    document.body,
  );
}
