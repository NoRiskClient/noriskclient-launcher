import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useSkinPreview } from "../../../../hooks/useSkinPreview";
import { toRendererCosmetic } from "../../../../lib/cosmetics/cosmeticRendererAssets";
import { MANNEQUIN_SKIN, rarityColor, showcaseFor } from "../../../../lib/cosmetics/shop-showcase";
import type { WishlistCard } from "../../../../types/player-profile";

const SHOT_SIZE = 480;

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
  const { originX, originY, zoom } = shot.showcase;

  return (
    <article
      className="themed-radius flex min-w-0 flex-col overflow-hidden border"
      style={{ borderColor: `color-mix(in srgb, ${color} 35%, rgba(255,255,255,0.08))` }}
    >
      <div
        className="relative aspect-square overflow-hidden"
        style={{ background: `radial-gradient(circle at 50% 60%, color-mix(in srgb, ${color} 22%, transparent), transparent 70%)` }}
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
      <div className="flex flex-col gap-1 px-3 pb-3 pt-2">
        <span className="fw-name fw-ink truncate">{item.name}</span>
        <span className="fw-meta flex items-center gap-1.5 truncate" style={{ color: `color-mix(in srgb, ${color} 80%, white)` }}>
          <span className="h-2 w-2 shrink-0 rounded-full" style={{ backgroundColor: color }} />
          {t(`friends.rarity.${rarity.toLowerCase()}`, { defaultValue: rarity })}
        </span>
        <span className="fw-name fw-num fw-muted">{price}</span>
      </div>
    </article>
  );
}
