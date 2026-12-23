const WEB_ADDRESS = /\bhttps?:\/\/[^\s<>"]+/gi;
const SENTENCE_END = /[.,;:!?']$/;

export interface TextPart {
  text: string;
  isLink: boolean;
}

function withoutSentenceEnd(address: string): string {
  let end = address;
  while (SENTENCE_END.test(end) || (end.endsWith(")") && end.split(")").length > end.split("(").length)) {
    end = end.slice(0, -1);
  }
  return end;
}

export function splitLinks(text: string): TextPart[] {
  const parts: TextPart[] = [];
  let done = 0;
  for (const match of text.matchAll(WEB_ADDRESS)) {
    const address = withoutSentenceEnd(match[0]);
    if (!URL.canParse(address)) continue;
    if (match.index > done) parts.push({ text: text.slice(done, match.index), isLink: false });
    parts.push({ text: address, isLink: true });
    done = match.index + address.length;
  }
  if (done < text.length) parts.push({ text: text.slice(done), isLink: false });
  return parts;
}
