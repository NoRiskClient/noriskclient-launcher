import { cn } from "../../lib/utils";

export function Redacted({ className }: { className?: string }) {
  return <span aria-hidden className={cn("inline-block h-[0.75em] w-[7ch] rounded-sm bg-white/25 align-middle", className)} />;
}
