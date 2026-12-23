const HOST = /^(?:[a-z0-9-]+\.)*(?!\d+(?::|$))[a-z0-9-]+(?::(\d{1,5}))?$/;
const USUAL_NAME = /^(?:[a-z0-9-]+\.){2,}noriskclient\.dev$/;

export function normalizeDevServer(raw: string): string | null {
  const host = raw.trim().toLowerCase().replace(/^https?:\/\//, "").replace(/\/+$/, "");
  const match = HOST.exec(host);
  if (!match) return null;
  const port = match[1] === undefined ? 443 : Number(match[1]);
  return port > 0 && port <= 65535 ? host : null;
}

export const isUsualDevServer = (host: string): boolean => USUAL_NAME.test(host);
