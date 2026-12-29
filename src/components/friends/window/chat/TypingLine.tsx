import { Trans } from "react-i18next";
import { sameUuid } from "../../../../lib/uuid";
import { useTypingStore } from "../../../../store/typing-store";

export function TypingLine({ chatId, friendUuid, friendName }: { chatId: string | undefined; friendUuid: string; friendName: string }) {
  const isTyping = useTypingStore((s) => !!chatId && sameUuid(s.friends[chatId], friendUuid));

  return (
    <div className="fw-typing fw-meta" aria-live="polite">
      {isTyping && (
        <>
          <span className="fw-typing-dots" aria-hidden>
            <i />
            <i />
            <i />
          </span>
          <span className="truncate">
            <Trans i18nKey="chat.typing" values={{ name: friendName }} components={{ name: <b className="fw-ink" /> }} />
          </span>
        </>
      )}
    </div>
  );
}
