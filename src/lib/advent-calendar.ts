export const ADVENT_CALENDAR_FLAG = "events.winter-cabin";

const SHOP_PAGE = "https://norisk.gg/shop/winter-cabin";
const GERMAN_SHOP_PAGE = "https://norisk.gg/de/shop/winter-cabin";

export function adventCalendarUrl(language: string | undefined): string {
  return language?.startsWith("de") ? GERMAN_SHOP_PAGE : SHOP_PAGE;
}
