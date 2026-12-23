import { messageTime, type ChatMessage } from "../../../../store/chat-store";
import { isSameDay } from "../time";

const GROUP_GAP_MS = 5 * 60 * 1000;

export function sortByTime(list: ChatMessage[]): ChatMessage[] {
  return [...list].sort((a, b) => messageTime(a) - messageTime(b));
}

export function mergeMessages(current: ChatMessage[], incoming: ChatMessage[]): ChatMessage[] {
  const byId = new Map(current.map((m) => [m.id, m]));
  let changed = false;
  for (const m of incoming) {
    if (!m?.id) continue;
    const prev = byId.get(m.id);
    if (JSON.stringify(prev) !== JSON.stringify(m)) {
      byId.set(m.id, m);
      changed = true;
    }
  }
  return changed ? sortByTime([...byId.values()]) : current;
}

export interface MessageRowData {
  message: ChatMessage;
  original: ChatMessage | undefined;
  ts: number;
  newDay: boolean;
  first: boolean;
  last: boolean;
  own: boolean;
}

function startsGroup(prev: ChatMessage | undefined, message: ChatMessage, showsQuotes: boolean): boolean {
  if (!prev || (showsQuotes && message.replyTo)) return true;
  const ts = messageTime(message);
  const prevTs = messageTime(prev);
  return !isSameDay(prevTs, ts) || prev.senderId !== message.senderId || ts - prevTs > GROUP_GAP_MS;
}

export function buildMessageRows(messages: ChatMessage[], me: string | undefined, showsQuotes: boolean): MessageRowData[] {
  const self = me?.toLowerCase();
  const byId = new Map(messages.map((m) => [m.id, m]));
  return messages.map((message, i) => {
    const prev = messages[i - 1];
    const next = messages[i + 1];
    const ts = messageTime(message);
    return {
      message,
      original: message.replyTo ? byId.get(message.replyTo.id) : undefined,
      ts,
      newDay: !prev || !isSameDay(messageTime(prev), ts),
      first: startsGroup(prev, message, showsQuotes),
      last: !next || startsGroup(message, next, showsQuotes),
      own: message.senderId?.toLowerCase() === self,
    };
  });
}
