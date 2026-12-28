import { forwardRef, useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { useThemeStore } from "../../../../store/useThemeStore";
import { ThemedDropdown, ThemedDropdownItem } from "./ThemedDropdown";

interface ThemedSelectTriggerProps {
  icon: string;
  label: string;
  open: boolean;
  size?: "sm" | "md";
  disabled?: boolean;
  onClick: () => void;
}

export const ThemedSelectTrigger = forwardRef<HTMLButtonElement, ThemedSelectTriggerProps>(
  function ThemedSelectTrigger({ icon, label, open, size = "md", disabled = false, onClick }, ref) {
    const accentColor = useThemeStore((s) => s.accentColor);
    const isSm = size === "sm";
    return (
      <button
        ref={ref}
        type="button"
        disabled={disabled}
        onClick={onClick}
        onMouseEnter={(e) => { e.currentTarget.style.backgroundColor = `${accentColor.value}33`; }}
        onMouseLeave={(e) => { e.currentTarget.style.backgroundColor = `${accentColor.value}1a`; }}
        style={{ backgroundColor: `${accentColor.value}1a`, borderColor: `${accentColor.value}40` }}
        className={`rounded-md border font-minecraft text-white flex items-center gap-1.5 transition-colors ${
          isSm ? "h-8 px-2.5 text-xs max-w-[220px]" : "w-full h-11 px-3 text-base justify-between"
        } ${disabled ? "opacity-60 cursor-default" : ""}`}
      >
        <span className="flex items-center gap-1.5 min-w-0">
          <Icon
            icon={icon}
            className={`flex-shrink-0 ${isSm ? "w-3.5 h-3.5" : "w-4 h-4"}`}
            style={{ color: accentColor.value }}
          />
          <span className="truncate">{label}</span>
        </span>
        <Icon
          icon="solar:alt-arrow-down-linear"
          className={`opacity-60 flex-shrink-0 transition-transform ${isSm ? "w-3 h-3" : "w-4 h-4"} ${open ? "rotate-180" : ""}`}
        />
      </button>
    );
  },
);

export interface ThemedSelectOption<T extends string> {
  value: T;
  label: string;
  icon: string;
}

interface ThemedSelectProps<T extends string> {
  value: T;
  options: ThemedSelectOption<T>[];
  onChange: (value: T) => void;
}

export function ThemedSelect<T extends string>({ value, options, onChange }: ThemedSelectProps<T>) {
  const triggerRef = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const selected = options.find((option) => option.value === value) ?? options[0];

  return (
    <div className="relative">
      <ThemedSelectTrigger
        ref={triggerRef}
        icon={selected.icon}
        label={selected.label}
        open={open}
        onClick={() => setOpen((v) => !v)}
      />
      <ThemedDropdown
        open={open}
        onClose={() => setOpen(false)}
        width="w-60"
        align="left"
        triggerRef={triggerRef}
        matchTriggerWidth
      >
        {options.map((option) => (
          <ThemedDropdownItem
            key={option.value}
            icon={option.icon}
            selected={option.value === value}
            onClick={() => {
              onChange(option.value);
              setOpen(false);
            }}
          >
            {option.label}
          </ThemedDropdownItem>
        ))}
      </ThemedDropdown>
    </div>
  );
}
