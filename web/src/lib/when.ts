import { getLocale } from "#lib/paraglide/runtime.js";

const steps = [
  ["day", 86_400],
  ["hour", 3600],
  ["minute", 60],
] as const;

/** "3 hours ago". After a week the date says more. */
export function ago(date: string): string {
  const seconds = (Date.parse(date) - Date.now()) / 1000;
  if (Math.abs(seconds) > 7 * 86_400) return day(date);
  const [unit, size] = steps.find((step) => Math.abs(seconds) >= step[1]) ?? ["minute", 60];
  const words = new Intl.RelativeTimeFormat(getLocale(), { numeric: "auto" });
  return words.format(Math.trunc(seconds / size), unit);
}

export function day(date: string): string {
  return new Intl.DateTimeFormat(getLocale(), { dateStyle: "medium" }).format(new Date(date));
}
