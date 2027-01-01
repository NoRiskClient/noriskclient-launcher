import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { useInView } from "react-intersection-observer";
import { Button } from "./buttons/Button";

interface LoadMoreTriggerProps {
  hasMore: boolean;
  fetching: boolean;
  failed: boolean;
  onLoadMore?: () => void;
  prefetchDistance: number;
  scrollArea?: Element | null;
}

export function LoadMoreTrigger({ hasMore, fetching, failed, onLoadMore, prefetchDistance, scrollArea }: LoadMoreTriggerProps) {
  const { t } = useTranslation();
  const { ref, inView } = useInView({ root: scrollArea, rootMargin: `${prefetchDistance}px 0px` });
  useEffect(() => {
    if (inView && hasMore && !fetching && !failed) onLoadMore?.();
  }, [inView, hasMore, fetching, failed, onLoadMore]);
  if (!hasMore) return null;
  if (failed) {
    return (
      <div className="col-span-full flex justify-center py-4">
        <Button variant="flat-secondary" size="sm" onClick={onLoadMore}>
          {t("common.try_again")}
        </Button>
      </div>
    );
  }
  return <div ref={ref} aria-hidden className="h-px w-full" />;
}
