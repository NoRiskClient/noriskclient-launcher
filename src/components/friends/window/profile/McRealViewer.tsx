import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import type { McRealPost } from "../../../../types/mcreal";
import { ImageViewer } from "../../../ui/ImageViewer";
import { useMcRealImage } from "../../../mcreal/useMcRealImage";

interface McRealViewerProps {
  posts: McRealPost[];
  index: number;
  onIndex: (index: number) => void;
  onClose: () => void;
}

export function McRealViewer({ posts, index, onIndex, onClose }: McRealViewerProps) {
  const { i18n } = useTranslation();
  const post = posts[index];
  const image = useMcRealImage(post.id, "primary", true);
  const navigate = useCallback(
    (delta: -1 | 1) => onIndex(Math.min(posts.length - 1, Math.max(0, index + delta))),
    [index, onIndex, posts.length],
  );
  const date = new Intl.DateTimeFormat(i18n.language, { day: "numeric", month: "long", year: "numeric" }).format(
    new Date(post.mcRealDate),
  );

  return (
    <ImageViewer
      src={image.url}
      icon="solar:camera-bold"
      title={date}
      onClose={onClose}
      position={{ index, total: posts.length }}
      onNavigate={navigate}
    />
  );
}
