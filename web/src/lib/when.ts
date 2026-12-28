import { m } from "#lib/texts.ts";
import { locale } from "#lib/locale.ts";

const steps = [
  ["day", 86_400],
  ["hour", 3600],
  ["minute", 60],
] as const;

// Making one of these takes longer than using it a hundred times.
const as = (options: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat(locale, options);
const clock = as({ timeStyle: "short" });
const dayOfYear = as({ day: "numeric", month: "short" });
const medium = as({ dateStyle: "medium" });
const both = as({ dateStyle: "medium", timeStyle: "short" });
const words = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });

/** "3 hours ago". After a week the date says more. */
export function ago(date: string): string {
  const seconds = (Date.parse(date) - Date.now()) / 1000;
  if (Math.abs(seconds) > 7 * 86_400) return day(date);
  if (Math.abs(seconds) < 60) return m.just_now();
  const [unit, size] = steps.find((step) => Math.abs(seconds) >= step[1])!;
  return words.format(Math.trunc(seconds / size), unit);
}

export const day = (date: string) => medium.format(new Date(date));

export const exactly = (date: string) => both.format(new Date(date));

/** As short as it can be: "14:02", "Yesterday", "21 Dec", "21 Dec 2024". */
export function short(date: string): string {
  const then = new Date(date);
  const now = new Date();
  const days = Math.round((now.setHours(0, 0, 0, 0) - new Date(then).setHours(0, 0, 0, 0)) / 864e5);
  if (days === 0) return clock.format(then);
  if (days === 1) return m.yesterday();
  return (then.getFullYear() === now.getFullYear() ? dayOfYear : medium).format(then);
}

const units = ["second", "minute", "hour", "day"].map(
  (unit) =>
    new Intl.NumberFormat(locale, {
      style: "unit",
      unit,
      unitDisplay: "long",
      maximumFractionDigits: 0,
    }),
);

/** "40 seconds", "3 minutes". Not more exact than anybody can know it. */
export function roughly(seconds: number): string {
  if (seconds < 55) return units[0]!.format(Math.max(5, Math.ceil(seconds / 5) * 5));
  if (seconds < 90 * 60) return units[1]!.format(Math.max(1, Math.round(seconds / 60)));
  if (seconds < 48 * 3600) return units[2]!.format(Math.round(seconds / 3600));
  return units[3]!.format(Math.round(seconds / 86_400));
}
