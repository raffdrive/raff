<script lang="ts">
  import { type DateValue, getLocalTimeZone, parseDate, today } from "@internationalized/date";
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import { Calendar } from "bits-ui";
  import { m } from "#lib/texts.ts";
  import { look, number, place } from "./days.ts";

  /** A day from today on, as "2026-12-31", or nothing yet. */
  let { label, value = $bindable() }: { label: string; value: string } = $props();

  const first = today(getLocalTimeZone());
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
      <Calendar.PrevButton class={look.step} aria-label={m.month_before()}>
        <ChevronLeft size={19} strokeWidth={1.75} aria-hidden="true" />
      </Calendar.PrevButton>
      <Calendar.Heading class="font-semibold" />
      <Calendar.NextButton class={look.step} aria-label={m.month_after()}>
        <ChevronRight size={19} strokeWidth={1.75} aria-hidden="true" />
      </Calendar.NextButton>
    </Calendar.Header>
    {#each months as { value: month, weeks } (month.toString())}
      <Calendar.Grid class={look.month}>
        <Calendar.GridHead>
          <Calendar.GridRow>
            {#each weekdays as name, index (index)}
              <Calendar.HeadCell class={look.weekday}>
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
                  <Calendar.Day class={[look.day, look.chosen]}>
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
