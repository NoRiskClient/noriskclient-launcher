interface CommandFailure {
  kind?: string;
  status?: number | null;
}

const SIGNED_OUT = /^NoToken|^NoCredentials/;

export function isConnectionProblem(error: unknown): boolean {
  const { kind = "", status } = (typeof error === "object" && error ? error : {}) as CommandFailure;
  if (status) return status >= 500;
  return !SIGNED_OUT.test(kind);
}

export function whenSlow<T>(request: Promise<T>, afterMs: number, onSlow: () => void): Promise<T> {
  const timer = setTimeout(onSlow, afterMs);
  return request.finally(() => clearTimeout(timer));
}
