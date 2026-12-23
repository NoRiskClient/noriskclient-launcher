import type React from "react";
import { useEffect, useRef } from "react";
import { toast as hotToast, Toaster as HotToaster, ToastBar, useToasterStore } from "react-hot-toast";
import { gsap } from "gsap";
import { useThemeStore } from "../../store/useThemeStore";
import { isMobile } from "../../lib/platform";
import { usePlayerAvatar } from "../../hooks/usePlayerAvatar";
import {
  getBorderRadiusClass,
  createRadiusStyle,
  getToastVariantStyles,
  getToastBaseStyles,
  TOAST_BASE_CLASSES
} from "./design-system";

function PlayerToastContent({ message, uuid }: { message: string; uuid: string }) {
  const avatarUrl = usePlayerAvatar({ uuid, size: 32 });

  return (
    <div className="flex items-center gap-3">
      {avatarUrl ? (
        <img
          src={avatarUrl}
          alt=""
          className="w-8 h-8 rounded flex-shrink-0"
          style={{ imageRendering: "pixelated" }}
        />
      ) : (
        <div className="w-8 h-8 rounded flex-shrink-0 bg-white/20 animate-pulse" />
      )}
      <span>{message}</span>
    </div>
  );
}

export const toast = {
  success: (message: string) => {
    const id = hotToast.success(message);
    animateToast(id);
    return id;
  },
  error: (message: string) => {
    const isShown = !!document.getElementById(`toast-${message}`);
    const id = hotToast.error(message, { id: message });
    if (!isShown) animateToast(id);
    return id;
  },
  loading: (message: string) => {
    const id = hotToast.loading(message);
    animateToast(id);
    return id;
  },
  info: (message: string) => {
    const id = hotToast(message);
    animateToast(id);
    return id;
  },
  player: (message: string, uuid: string) => {
    const id = hotToast(
      (t) => <PlayerToastContent message={message} uuid={uuid} />,
      { duration: 3000 }
    );
    animateToast(id);
    return id;
  },
  custom: (message: string, icon?: React.ReactNode) => {
    const id = hotToast.custom((t) => (
      <div className="flex items-center gap-3">
        {icon && <div className="flex-shrink-0">{icon}</div>}
        <span>{message}</span>
      </div>
    ));
    animateToast(id);
    return id;
  },
  dismiss: (id?: string) => {
    hotToast.dismiss(id);
  },
};

function animateToast(id: string) {
  if (isMobile) return;
  setTimeout(() => {
    const toastElement = document.getElementById(`toast-${id}`);
    if (toastElement) {
      gsap.fromTo(
        toastElement,
        {
          x: 50,
          opacity: 0,
          scale: 0.95,
        },
        {
          x: 0,
          opacity: 1,
          scale: 1,
          duration: 0.4,
          ease: "power2.out",
        },
      );
    }
  }, 10);
}

const REDUCED_MOTION =
  typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

const ENTER = isMobile ? "toast-drop-in 0.35s cubic-bezier(0.2, 0.9, 0.3, 1) forwards" : "toast-slide-in 0.4s cubic-bezier(0.22, 1.2, 0.36, 1) forwards";
const LEAVE = isMobile ? "toast-lift-out 0.25s ease-in forwards" : "toast-slide-out 0.25s ease-in forwards";

function useOneToastAtATime(enabled: boolean) {
  const { toasts } = useToasterStore();
  useEffect(() => {
    if (!enabled) return;
    const shown = toasts.filter((item) => item.visible).sort((a, b) => b.createdAt - a.createdAt);
    for (const older of shown.slice(1)) hotToast.dismiss(older.id);
  }, [enabled, toasts]);
}

export function GlobalToaster() {
  const accentColor = useThemeStore((state) => state.accentColor);
  const borderRadius = useThemeStore((state) => state.borderRadius);
  const isBackgroundAnimationEnabled = useThemeStore(
    (state) => state.isBackgroundAnimationEnabled,
  );
  const toasterRef = useRef<HTMLDivElement>(null);
  useOneToastAtATime(isMobile);

  const borderRadiusStyle = createRadiusStyle(borderRadius);
  const borderRadiusClass = getBorderRadiusClass(borderRadius);
  const baseStyles = getToastBaseStyles({ accentColor: accentColor.value, borderRadius });

  useEffect(() => {
    if (!isBackgroundAnimationEnabled) return;

    const toasts = document.querySelectorAll('[id^="toast-"]');
    toasts.forEach((toast) => {
      gsap.to(toast, {
        backgroundColor: `${accentColor.value}30`,
        borderColor: `${accentColor.value}80`,
        borderBottomColor: accentColor.value,
        duration: 0.2,
        ease: "power2.out",
      });
    });
  }, [accentColor, isBackgroundAnimationEnabled]);

  return (
    <div ref={toasterRef}>
      <HotToaster
        position={isMobile ? "top-center" : "top-right"}
        containerStyle={isMobile ? { top: "calc(env(safe-area-inset-top) + 6px)", left: 16, right: 16 } : { top: 96, right: 24 }}
        toastOptions={{
          className: `${TOAST_BASE_CLASSES} ${borderRadiusClass}`,
          style: baseStyles,
          success: {
            style: {
              ...getToastVariantStyles("success", accentColor.value),
              boxShadow: "none",
              ...borderRadiusStyle,
            },
            iconTheme: {
              primary: "#059669",
              secondary: "#d1fae5",
            },
          },
          error: {
            style: {
              ...getToastVariantStyles("error", accentColor.value),
              boxShadow: "none",
              ...borderRadiusStyle,
            },
            iconTheme: {
              primary: "#dc2626",
              secondary: "#fee2e2",
            },
          },
          loading: {
            style: {
              ...getToastVariantStyles("default", accentColor.value),
              boxShadow: "none",
              ...borderRadiusStyle,
            },
            iconTheme: {
              primary: accentColor.value,
              secondary: "#ffffff",
            },
            duration: Infinity,
          },
          duration: 3000,
        }}
      >
        {(item) => (
          <div className={isMobile ? "w-full" : undefined} onClick={isMobile ? () => hotToast.dismiss(item.id) : undefined}>
            <ToastBar
              toast={item}
              style={{
                ...item.style,
                ...(isMobile ? { width: "100%", maxWidth: "none", justifyContent: "flex-start" } : {}),
                animation: REDUCED_MOTION ? undefined : item.visible ? ENTER : LEAVE,
              }}
            />
          </div>
        )}
      </HotToaster>
    </div>
  );
}
