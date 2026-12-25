export const TYPING_RENEW_MS = 2000;

export type TypingFriends = Record<string, string>;

export interface TypingEvent {
  chatId: string;
  userId: string;
  typing: boolean;
}

export function applyTyping(current: TypingFriends, { chatId, userId, typing }: TypingEvent): TypingFriends {
  if (typing) return { ...current, [chatId]: userId };
  if (current[chatId] !== userId) return current;
  const { [chatId]: _, ...others } = current;
  return others;
}

export function createTypingPulse(send: () => void, now: () => number = Date.now) {
  let sentAt = -Infinity;
  return {
    typed: (text: string) => {
      if (!text.trim() || now() - sentAt < TYPING_RENEW_MS) return;
      sentAt = now();
      send();
    },
    reset: () => {
      sentAt = -Infinity;
    },
  };
}
