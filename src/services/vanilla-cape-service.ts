import { invoke } from "@tauri-apps/api/core";
import type { VanillaCape } from "../types/vanillaCapes";

const CAPES_MAX_AGE_MS = 5 * 60_000;
const RETRY_AFTER_FAILURE_MS = 60_000;

interface CachedCapes {
  accountId: string;
  expiresAt: number;
  capes: Promise<VanillaCape[]>;
  failed?: boolean;
}

let cached: CachedCapes | null = null;

export function getOwnedVanillaCapes(accountId: string): Promise<VanillaCape[]> {
  if (cached?.accountId === accountId && Date.now() < cached.expiresAt) return cached.capes;

  const entry: CachedCapes = {
    accountId,
    expiresAt: Date.now() + CAPES_MAX_AGE_MS,
    capes: invoke<VanillaCape[]>("get_owned_vanilla_capes"),
  };
  entry.capes.catch(() => {
    entry.failed = true;
    entry.expiresAt = Date.now() + RETRY_AFTER_FAILURE_MS;
  });
  cached = entry;
  return entry.capes;
}

export function retryOwnedVanillaCapes(accountId: string): Promise<VanillaCape[]> {
  if (cached?.failed) cached = null;
  return getOwnedVanillaCapes(accountId);
}

export async function getEquippedVanillaCape(accountId: string): Promise<VanillaCape | null> {
  return findEquipped(await getOwnedVanillaCapes(accountId));
}

export function findEquipped(capes: VanillaCape[]): VanillaCape | null {
  return capes.find((cape) => cape.equipped) ?? null;
}

export async function equipVanillaCape(capeId: string | null): Promise<void> {
  await invoke("equip_vanilla_cape", { capeId });
  await rememberEquipped(capeId);
}

async function rememberEquipped(capeId: string | null): Promise<void> {
  const entry = cached;
  const known = await entry?.capes.catch(() => null);
  if (!entry || !known || cached !== entry) return;
  const capes = known.map((cape) => ({ ...cape, equipped: cape.id === capeId, active: cape.id === capeId }));
  cached = { ...entry, capes: Promise.resolve(capes) };
}
