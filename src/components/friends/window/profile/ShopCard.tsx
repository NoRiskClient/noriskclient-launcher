import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useSkinPreview } from "../../../../hooks/useSkinPreview";
import { toRendererCosmetic } from "../../../../lib/cosmetics/cosmeticRendererAssets";
import { MANNEQUIN_SKIN, rarityColor, showcaseFor } from "../../../../lib/cosmetics/shop-showcase";
import type { WishlistCard } from "../../../../types/player-profile";
import { useThemeStore } from "../../../../store/useThemeStore";
import { glassSurface } from "../../../../mobile/glass";
import { isIos, isMobile } from "../../../../lib/platform";
import { openExternalUrl } from "../../../../services/tauri-service";
import { websiteUrl } from "../../../../config/legal";

const SHOT_SIZE = 480;
const REST_POSE = {};

function useShowcaseShot(item: WishlistCard) {
  const showcase = showcaseFor(item.cosmeticType, item.pieces.length > 1);
  const worn = useMemo(
    () =>
      item.cosmetics.map((dto) => {
        const cosmetic = toRendererCosmetic(dto);
        return { id: cosmetic.cosmeticId, type: cosmetic.type, urls: cosmetic.urls };
      }),
    [item.cosmetics],
  );
  const { url } = useSkinPreview(!item.image && worn.length > 0, {
    textureUrl: MANNEQUIN_SKIN,
    cosmetics: worn,
    emote: null,
    bones: REST_POSE,
    rotation: showcase.turn,
    fit: false,
    crop: false,
    width: SHOT_SIZE,
    height: SHOT_SIZE,
    fallbackUrl: null,
  });
  return { src: item.image ?? (url || null), framed: !item.image, showcase };
}

export function ShopCard({ item }: { item: WishlistCard }) {
  const { t, i18n } = useTranslation();
  const rarity = item.rarity.toUpperCase();
  const color = rarityColor(rarity);
  const price = new Intl.NumberFormat(i18n.language, { style: "currency", currency: "EUR" }).format(item.priceCents / 100);
  const shot = useShowcaseShot(item);
  const accent = useThemeStore((state) => state.accentColor.value);
  const { originX, originY, zoom } = shot.showcase;

  const shopUrl = !isMobile && item.shopPath ? websiteUrl(item.shopPath, i18n.language) : null;

  return (
    <article
      className={`themed-radius flex min-w-0 flex-col overflow-hidden ${shopUrl ? "cursor-pointer transition-transform hover:-translate-y-0.5" : ""}`}
      style={glassSurface(accent)}
      onClick={shopUrl ? () => openExternalUrl(shopUrl) : undefined}
      title={shopUrl ? t("friends.wishlist_open_shop") : undefined}
    >
      <div
        className="relative aspect-square overflow-hidden"
        style={{
          background: `radial-gradient(ellipse 55% 14% at 50% 90%, rgba(0,0,0,0.45), transparent 70%), radial-gradient(circle at 50% 55%, color-mix(in srgb, ${color} 18%, transparent), transparent 65%)`,
        }}
      >
        {shot.src ? (
          <img
            src={shot.src}
            alt=""
            draggable={false}
            className="absolute inset-0 h-full w-full object-contain"
            style={
              shot.framed
                ? {
                    transformOrigin: `${originX * 100}% ${originY * 100}%`,
                    transform: `translate(${(0.5 - originX) * 100}%, ${(0.5 - originY) * 100}%) scale(${zoom})`,
                  }
                : undefined
            }
          />
        ) : (
          <span className="themed-radius absolute inset-3 animate-pulse bg-white/5" />
        )}
      </div>
      <div className="flex flex-col gap-1.5 px-3 pb-3 pt-1">
        <span className="fw-name truncate text-white">{item.name}</span>
        <div className="flex items-center justify-between gap-2">
          <span
            className="fw-meta truncate rounded-full px-2 py-0.5"
            style={{ backgroundColor: `color-mix(in srgb, ${color} 18%, transparent)`, color: `color-mix(in srgb, ${color} 75%, white)` }}
          >
            {t(`friends.rarity.${rarity.toLowerCase()}`, { defaultValue: rarity })}
          </span>
          {!isIos && <span className="fw-meta fw-num shrink-0 text-white/60">{price}</span>}
        </div>
      </div>
    </article>
  );
}
