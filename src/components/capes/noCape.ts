import type { CosmeticCape } from "../../types/noriskCapes";
import type { CapeSelection } from "./CapeList";

export const NO_CAPE_ID = "no-cape";

export const NO_CAPE_SELECTION: CapeSelection = { capeId: NO_CAPE_ID, capeUrl: null, uses: null };

export function createNoCapePlaceholder(): CosmeticCape {
  return {
    _id: NO_CAPE_ID,
    accepted: true,
    uses: 0,
    firstSeen: "",
    moderatorMessage: "",
    creationDate: 0,
    elytra: false,
  };
}
