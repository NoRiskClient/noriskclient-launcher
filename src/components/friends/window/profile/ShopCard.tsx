import { useTranslation } from "react-i18next";
import { useSkinPreview } from "../../../../hooks/useSkinPreview";
import { toRendererCosmetic } from "../../../../lib/cosmetics/cosmeticRendererAssets";
import { MANNEQUIN_SKIN, rarityColor, showcaseFor, WHOLE_SHOWCASE } from "../../../../lib/cosmetics/shop-showcase";
import type { WishlistCard } from "../../../../types/player-profile";

function useShowcaseImage(item: WishlistCard) {
  const showcase = showcaseFor(item.cosmeticType);
  const cosmetic = item.cosmetic ? toRendererCosmetic(item.cosmetic) : null;
  const { url } = useSkinPreview(!item.image && !!cosmetic, {
    textureUrl: MANNEQUIN_SKIN,
    cosmetics: cosmetic ? [{ id: cosmetic.cosmeticId, type: cosmetic.type, urls: cosmetic.urls }] : [],
    emote: null,
    rotation: showcase.turn,
    fit: true,
    crop: true,
    width: 320,
    height: 420,
    fallbackUrl: null,
  });
  return { src: item.image ?? (url || null), showcase: item.image ? WHOLE_SHOWCASE : showcase };
}


export function ShopCard({ item }: { item: WishlistCard }) {
  const { t, i18n } = useTranslation();
  const rarity = item.rarity.toUpperCase();
  const color = rarityColor(rarity);
  const price = new Intl.NumberFormat(i18n.language, { style: "currency", currency: "EUR" }).format(item.priceCents / 100);
  const shot = useShowcaseImage(item);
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
            style={{ transform: `scale(${shot.showcase.zoom})`, transformOrigin: `50% ${shot.showcase.focusY}%` }}
          />
        ) : (
          <span className="absolute inset-3 themed-radius animate-pulse bg-white/5" />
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
