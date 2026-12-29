<script lang="ts">
  import { type DateValue, getLocalTimeZone, parseDate, today } from "@internationalized/date";
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import { Calendar } from "bits-ui";
  import { locale } from "#lib/locale.ts";
  import { m } from "#lib/texts.ts";

  /** A day from today on, as "2026-12-31", or nothing yet. */
  let { label, value = $bindable() }: { label: string; value: string } = $props();

  // Some places count years in another way. The days here are the ones of this calendar.
  const place = new Intl.Locale(locale, { calendar: "gregory" }).toString();
  const number = new Intl.NumberFormat(locale);
  const first = today(getLocalTimeZone());
  const button =
    "grid tap place-items-center rounded-control text-mute hover:bg-soft hover:text-ink disabled:opacity-45 rtl:-scale-x-100";
</script>

<Calendar.Root
  type="single"
  locale={place}
  calendarLabel={label}
  minValue={first}
  preventDeselect
  initialFocus
  disableDaysOutsideMonth
  bind:value={
    () => (value ? parseDate(value) : undefined),
    (day?: DateValue) => (value = day?.toString() ?? "")
  }
  class="mx-auto max-w-80"
>
  {#snippet children({ months, weekdays })}
    <Calendar.Header class="flex items-center justify-between">
      <Calendar.PrevButton class={button} aria-label={m.month_before()}>
        <ChevronLeft size={19} strokeWidth={1.75} aria-hidden="true" />
      </Calendar.PrevButton>
      <Calendar.Heading class="font-semibold" />
      <Calendar.NextButton class={button} aria-label={m.month_after()}>
        <ChevronRight size={19} strokeWidth={1.75} aria-hidden="true" />
      </Calendar.NextButton>
    </Calendar.Header>
    {#each months as { value: month, weeks } (month.toString())}
      <Calendar.Grid class="mt-1 w-full table-fixed text-center">
        <Calendar.GridHead>
          <Calendar.GridRow>
            {#each weekdays as name, index (index)}
              <Calendar.HeadCell class="h-9 text-small font-normal text-mute">
                {name}
              </Calendar.HeadCell>
            {/each}
          </Calendar.GridRow>
        </Calendar.GridHead>
        <Calendar.GridBody>
          {#each weeks as week (week[0]!.toString())}
            <Calendar.GridRow>
              {#each week as date (date.toString())}
                <Calendar.Cell {date} {month} class="p-0">
                  <Calendar.Day
                    class="mx-auto grid h-11 max-w-11 cursor-pointer place-items-center rounded-control hover:bg-soft data-disabled:cursor-default data-disabled:bg-transparent data-disabled:opacity-45 data-outside-month:invisible data-selected:bg-button data-selected:font-semibold data-selected:text-button-ink data-today:not-data-selected:font-semibold data-today:not-data-selected:text-accent"
                  >
                    {number.format(date.day)}
                  </Calendar.Day>
                </Calendar.Cell>
              {/each}
            </Calendar.GridRow>
          {/each}
        </Calendar.GridBody>
      </Calendar.Grid>
    {/each}
  {/snippet}
</Calendar.Root>
