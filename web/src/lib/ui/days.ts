import { locale } from "#lib/locale.ts";

// Some places count years in another way. The days here are the ones of this calendar.
export const place = new Intl.Locale(locale, { calendar: "gregory" }).toString();
export const number = new Intl.NumberFormat(locale);

/** How the parts of a calendar look. */
export const look = {
  step: "grid tap place-items-center rounded-control text-mute hover:bg-soft hover:text-ink disabled:opacity-45 rtl:-scale-x-100",
  month: "mt-1 w-full table-fixed text-center",
  weekday: "h-9 text-small font-normal text-mute",
  day: "mx-auto grid h-11 max-w-11 cursor-pointer place-items-center rounded-control hover:bg-soft data-disabled:cursor-default data-disabled:bg-transparent data-disabled:opacity-45 data-outside-month:invisible data-today:not-data-selected:font-semibold data-today:not-data-selected:text-accent",
  chosen: "data-selected:bg-button data-selected:font-semibold data-selected:text-button-ink",
};
