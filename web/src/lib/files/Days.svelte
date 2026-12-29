<script lang="ts">
  import { getLocalTimeZone, parseDate, today } from "@internationalized/date";
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import { type DateRange, RangeCalendar } from "bits-ui";
  import { m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import { look, number, place } from "#lib/ui/days.ts";
  import Dialog from "#lib/ui/Dialog.svelte";

  let {
    value,
    onchoose,
    onclose,
  }: {
    /** As in the address, such as "2026-03-14..2026-03-20". */
    value?: string;
    onchoose: (days: string) => void;
    onclose: () => void;
  } = $props();

  const last = today(getLocalTimeZone());
  const isDay = /^\d{4}-\d\d-\d\d$/;
  // svelte-ignore state_referenced_locally (it is where somebody begins)
  const [from, until] = (value ?? "").split("..").map((day) => (isDay.test(day) ? day : undefined));
  let days = $state.raw<DateRange>({
    start: from ? parseDate(from) : undefined,
    end: from ? parseDate(until ?? from) : undefined,
  });

  /** Known before there is an end. */
  // svelte-ignore state_referenced_locally (it is where somebody begins)
  let start = $state.raw(days.start);

  function choose() {
    const end = days.end ?? start;
    if (start && end) onchoose(end.compare(start) ? `${start}..${end}` : `${start}`);
    onclose();
  }
</script>

<!-- Whoever presses only one day means this day. -->
<Dialog title={m.days_title()} {onclose}>
  <RangeCalendar.Root
    locale={place}
    calendarLabel={m.days_title()}
    maxValue={last}
    disableDaysOutsideMonth
    bind:value={days}
    onStartValueChange={(day) => (start = day)}
    class="mx-auto max-w-80"
  >
    {#snippet children({ months, weekdays })}
      <RangeCalendar.Header class="flex items-center justify-between">
        <RangeCalendar.PrevButton class={look.step} aria-label={m.month_before()}>
          <ChevronLeft size={19} strokeWidth={1.75} aria-hidden="true" />
        </RangeCalendar.PrevButton>
        <RangeCalendar.Heading class="font-semibold" />
        <RangeCalendar.NextButton class={look.step} aria-label={m.month_after()}>
          <ChevronRight size={19} strokeWidth={1.75} aria-hidden="true" />
        </RangeCalendar.NextButton>
      </RangeCalendar.Header>
      {#each months as { value: month, weeks } (month.toString())}
        <RangeCalendar.Grid class={look.month}>
          <RangeCalendar.GridHead>
            <RangeCalendar.GridRow>
              {#each weekdays as name, index (index)}
                <RangeCalendar.HeadCell class={look.weekday}>{name}</RangeCalendar.HeadCell>
              {/each}
            </RangeCalendar.GridRow>
          </RangeCalendar.GridHead>
          <RangeCalendar.GridBody>
            {#each weeks as week (week[0]!.toString())}
              <RangeCalendar.GridRow>
                {#each week as date (date.toString())}
                  <RangeCalendar.Cell {date} {month} class="p-0">
                    <RangeCalendar.Day
                      class={[
                        look.day,
                        "data-highlighted:bg-soft data-selected:bg-selected data-selection-end:bg-button data-selection-end:font-semibold data-selection-end:text-button-ink data-selection-start:bg-button data-selection-start:font-semibold data-selection-start:text-button-ink",
                      ]}
                    >
                      {number.format(date.day)}
                    </RangeCalendar.Day>
                  </RangeCalendar.Cell>
                {/each}
              </RangeCalendar.GridRow>
            {/each}
          </RangeCalendar.GridBody>
        </RangeCalendar.Grid>
      {/each}
    {/snippet}
  </RangeCalendar.Root>
  <div class="mt-5 flex flex-wrap gap-3 *:flex-1">
    <Button onclick={onclose}>{m.cancel()}</Button>
    <Button look="main" disabled={!start} onclick={choose}>{m.days_choose()}</Button>
  </div>
</Dialog>
