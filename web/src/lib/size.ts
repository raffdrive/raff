import { locale } from "#lib/locale.ts";
import { m } from "#lib/texts.ts";

const units = ["kilobyte", "megabyte", "gigabyte", "terabyte", "petabyte"].map(
  (unit) => new Intl.NumberFormat(locale, { style: "unit", unit, maximumSignificantDigits: 3 }),
);

/** "2.4 MB" */
export function size(bytes: number): string {
  let [count, unit] = [bytes / 1000, 0];
  while (count >= 999.5 && unit < units.length - 1) [count, unit] = [count / 1000, unit + 1];
  return units[unit]!.format(unit ? count : Math.ceil(count));
}

/** "2.4 MB of 10 GB used" */
export function usedOf(drive: { usedBytes: number; limitBytes?: number | null }): string {
  const [used, limit] = [size(drive.usedBytes), drive.limitBytes && size(drive.limitBytes)];
  return limit ? m.used_of({ used, limit }) : m.used_only({ used });
}

const numbers = new Intl.NumberFormat(locale);

/** "1,284" */
export const count = (number: number) => numbers.format(number);

/** For a field where somebody types a limit in GB. Empty means none. */
export const inGb = (bytes?: number | null) => (bytes ? String(bytes / 1e9) : "");
export const toBytes = (gb: string) => (Number(gb) > 0 ? Math.round(Number(gb) * 1e9) : null);
/** "1,284", or "10,000+" if nobody counted to the end. */
export const countOf = (number: number, isMore: boolean) => `${count(number)}${isMore ? "+" : ""}`;
