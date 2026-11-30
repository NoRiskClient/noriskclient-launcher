import { useEffect, useRef } from "react";
import { cn } from "../../../lib/utils";

export function McRealRollingNumber({ value, className }: { value: number; className?: string }) {
  const previous = useRef(value);
  const roll = value === previous.current ? null : value > previous.current ? "mcreal-roll-up" : "mcreal-roll-down";

  useEffect(() => {
    previous.current = value;
  }, [value]);

  return (
    <span className={cn("fw-num relative inline-flex overflow-hidden", className)}>
      <span key={value} className={roll ?? undefined}>
        {value}
      </span>
    </span>
  );
}
