import type { CardBackground, Profile } from "../../types/profile";
import { autoPattern, blockUrl, patternStyle } from "../../lib/card-backgrounds";
import { useLatestScreenshot } from "../../hooks/useLatestScreenshot";
import { useCardImage } from "../../hooks/useCardImage";
import { useAsyncResource } from "../../hooks/useAsyncResource";
import { firstFrameUrl } from "../../lib/texture-image";

interface CardBackgroundLayerProps {
  profile: Profile;
  background: CardBackground | null;
  accent: string;
}

export function CardBackgroundLayer({ profile, background, accent }: CardBackgroundLayerProps) {
  const screenshot = useLatestScreenshot(background?.type === "screenshot" ? profile.id : null);
  const image = useCardImage(background?.type === "image" ? background.source : null, profile.id);
  const blockTexture = background?.type === "block" ? blockUrl(background.id) : null;
  const { data: block } = useAsyncResource<string | null>(
    blockTexture ? () => firstFrameUrl(blockTexture).catch(() => blockTexture) : null,
    [blockTexture],
    null,
    { cacheKey: blockTexture ? `block-first-frame:${blockTexture}` : undefined },
  );
  const photo = screenshot ?? image;

  if (photo) {
    return <img src={photo} alt="" draggable={false} className="absolute inset-0 w-full h-full object-cover blur-[2px] scale-105" />;
  }
  if (block) {
    return (
      <>
        <div
          className="absolute inset-0"
          style={{ backgroundImage: `url(${block})`, backgroundSize: "auto 100%", imageRendering: "pixelated", maskImage: "linear-gradient(to bottom, black 20%, transparent 95%)" }}
        />
        <div
          className="absolute inset-0"
          style={{ background: "radial-gradient(ellipse at center, rgba(0,0,0,0) 40%, rgba(0,0,0,0.15) 75%, rgba(0,0,0,0.4) 100%)" }}
        />
      </>
    );
  }
  const pattern = background?.type === "pattern" ? background.id : autoPattern(profile.id);
  return <div className="absolute inset-0" style={patternStyle(pattern, accent)} />;
}

export function ProfileCardBackdrop({ profile, accent }: { profile: Profile; accent: string }) {
  return (
    <div className="absolute inset-0 -z-10 pointer-events-none overflow-hidden">
      <CardBackgroundLayer profile={profile} background={profile.background} accent={accent} />
      <div className="absolute inset-0 bg-gradient-to-t from-black/60 via-black/10 to-transparent" />
    </div>
  );
}
