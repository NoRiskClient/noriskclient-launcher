type BackHandler = () => void;
type LayersListener = (hasLayers: boolean) => void;

export function createBackStack() {
  const handlers: { handle: BackHandler }[] = [];
  const listeners = new Set<LayersListener>();
  const notify = () => listeners.forEach((listener) => listener(handlers.length > 0));
  return {
    push(handle: BackHandler): () => void {
      const entry = { handle };
      handlers.push(entry);
      if (handlers.length === 1) notify();
      return () => {
        const index = handlers.indexOf(entry);
        if (index < 0) return;
        handlers.splice(index, 1);
        if (handlers.length === 0) notify();
      };
    },
    back(): boolean {
      const top = handlers[handlers.length - 1];
      if (!top) return false;
      top.handle();
      return true;
    },
    hasLayers: () => handlers.length > 0,
    subscribe(listener: LayersListener): () => void {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}
