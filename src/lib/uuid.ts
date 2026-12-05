export const normalizeUuid = (uuid: string) => uuid.replace(/-/g, "").toLowerCase();

export const sameUuid = (a: string | null | undefined, b: string | null | undefined) =>
  !!a && !!b && normalizeUuid(a) === normalizeUuid(b);
