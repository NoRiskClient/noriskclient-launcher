import { createContext, useContext, useLayoutEffect, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useThemeStore } from "../../store/useThemeStore";
import { AdCaption, AdFrame, MAIN_AD_SLOT, useAdSize } from "./AdCard";
import { NewsSection } from "../news/NewsSection";
import { RailWidgetSlot } from "./widgets/RailWidgetSlot";
import { AdOptInWidget, useAskForAds } from "./AdOptInWidget";

const RAIL_BORDER = 2;
const AD_PADDING = 12;
const RAIL_GAP = 12;
const RAIL_SLOT = { width: 300, height: 250 };
const AD_RAIL_WIDTH = RAIL_SLOT.width + AD_PADDING * 2 + RAIL_BORDER * 2;

interface RailSlot {
  target: HTMLElement | null;
  headerTarget: HTMLElement | null;
  setPanels: (update: (count: number) => number) => void;
}

const RailContext = createContext<RailSlot>({ target: null, headerTarget: null, setPanels: () => {} });

export function AdRailLayout({ children }: { children: ReactNode }) {
  const accentColor = useThemeStore((state) => state.accentColor);
  const railAd = useAdSize(MAIN_AD_SLOT);
  const askForAds = useAskForAds();
  const [target, setTarget] = useState<HTMLElement | null>(null);
  const [headerTarget, setHeaderTarget] = useState<HTMLElement | null>(null);
  const [panels, setPanels] = useState(0);

  return (
    <RailContext.Provider value={{ target, headerTarget, setPanels }}>
      <div className="h-full flex flex-col">
        <div ref={setHeaderTarget} className="shrink-0" />
        <div
          data-page-area
          className="relative flex-1 min-h-0"
          style={{ ["--ad-rail-width" as string]: `${AD_RAIL_WIDTH + RAIL_GAP}px` }}
        >
          <div className="absolute inset-0 overflow-hidden" style={{ paddingRight: "var(--ad-rail-width)" }}>
            {children}
          </div>
          <aside
            className="absolute top-0 right-0 bottom-0 z-20 py-3"
            style={{ paddingRight: RAIL_GAP }}
          >
            <div
              className="h-full flex flex-col rounded-lg overflow-hidden backdrop-blur-lg"
              style={{
                width: AD_RAIL_WIDTH,
                border: `${RAIL_BORDER}px solid ${accentColor.value}40`,
                background: `linear-gradient(180deg, ${accentColor.value}1f, ${accentColor.value}0a), rgba(0, 0, 0, 0.3)`,
              }}
            >
              <div ref={setTarget} className="flex-1 min-h-0 flex flex-col gap-2 p-2.5 overflow-y-auto custom-scrollbar">
                {panels === 0 && <NewsSection />}
              </div>
              <div className="shrink-0 flex flex-col gap-2 p-3 pt-0">
                {railAd ? (
                  <>
                    <AdFrame slot={MAIN_AD_SLOT} size={railAd} />
                    <AdCaption slot={MAIN_AD_SLOT} />
                  </>
                ) : askForAds ? (
                  <AdOptInWidget {...RAIL_SLOT} />
                ) : (
                  <RailWidgetSlot {...RAIL_SLOT} />
                )}
              </div>
            </div>
          </aside>
        </div>
      </div>
    </RailContext.Provider>
  );
}

export function RailPanel({ children }: { children: ReactNode }) {
  const { target, setPanels } = useContext(RailContext);

  useLayoutEffect(() => {
    setPanels((count) => count + 1);
    return () => setPanels((count) => count - 1);
  }, [setPanels]);

  return target ? createPortal(children, target) : null;
}

export function RailHeader({ children }: { children: ReactNode }) {
  const { headerTarget } = useContext(RailContext);
  return headerTarget ? createPortal(children, headerTarget) : null;
}
