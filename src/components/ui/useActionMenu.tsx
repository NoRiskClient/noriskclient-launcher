import { useCallback, useState, type MouseEvent } from "react";
import { isMobile } from "../../lib/platform";
import { MobileSheet } from "../../mobile/MobileSheet";
import { SheetAction } from "../../mobile/SheetAction";
import { SettingsContextMenu, menuBelow, type ContextMenuItem } from "./SettingsContextMenu";

export type ActionMenuItem = ContextMenuItem<null>;

interface OpenActionMenu {
  title: string;
  items: ActionMenuItem[];
  position: { x: number; y: number } | null;
}

export function useActionMenu() {
  const [menu, setMenu] = useState<OpenActionMenu | null>(null);
  const close = useCallback(() => setMenu(null), []);

  const open = useCallback((title: string, items: ActionMenuItem[], event?: MouseEvent) => {
    if (items.length === 0) return;
    let position: OpenActionMenu["position"] = null;
    if (event && !isMobile) {
      event.preventDefault();
      event.stopPropagation();
      position = event.type === "contextmenu" ? { x: event.clientX, y: event.clientY } : menuBelow(event.currentTarget);
    }
    setMenu({ title, items, position });
  }, []);

  const element = menu?.position ? (
    <SettingsContextMenu target={null} isOpen position={menu.position} items={menu.items} onClose={close} compact />
  ) : menu ? (
    <MobileSheet title={menu.title} onClose={close}>
      <div className="flex flex-col pb-2">
        {menu.items.map((item) => (
          <div key={item.id}>
            {item.separator && <div className="my-1 h-px bg-white/10" />}
            <SheetAction
              icon={item.icon}
              label={item.label}
              danger={item.destructive}
              onClick={() => {
                close();
                item.onClick(null);
              }}
            />
          </div>
        ))}
      </div>
    </MobileSheet>
  ) : null;

  return { open, element };
}
