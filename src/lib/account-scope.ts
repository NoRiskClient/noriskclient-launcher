import type { StoreApi } from "zustand";

export function createScope() {
  let current = 0;
  const listeners = new Set<() => void>();
  const guard = () => {
    const started = current;
    return () => started === current;
  };
  return {
    guard,
    current: () => current,
    begin: () => {
      current++;
      listeners.forEach((listener) => listener());
      return guard();
    },
    onChange: (listener: () => void) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    untilNext: <F extends (...args: never[]) => unknown>(action: F): F => {
      const isCurrent = guard();
      return ((...args: Parameters<F>) => (isCurrent() ? action(...args) : undefined)) as F;
    },
  };
}

export const accountScope = createScope();

export function forgetOnSwitch<S extends object>(
  store: Pick<StoreApi<S>, "getInitialState" | "getState" | "setState">,
  keep: (keyof S)[] = [],
  scope = accountScope,
) {
  scope.onChange(() => {
    const kept = Object.fromEntries(keep.map((key) => [key, store.getState()[key]])) as Partial<S>;
    store.setState({ ...store.getInitialState(), ...kept });
  });
}
