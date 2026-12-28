<script lang="ts" module>
  /** The last photo had a place, so the next one probably has too. */
  const before = { hadPlace: false };
</script>

<script lang="ts">
  import ExternalLink from "@lucide/svelte/icons/external-link";
  import { createQuery } from "@tanstack/svelte-query";
  import { createAboutPhoto } from "#lib/api/index.ts";
  import { locale } from "#lib/locale.ts";
  import { m } from "#lib/paraglide/messages.js";
  import { exactly } from "#lib/when.ts";
  import type { Line } from "./actions.ts";

  let { item, isSettled }: { item: Line; isSettled: boolean } = $props();

  const about = createAboutPhoto(
    () => item.id,
    () => ({ query: { enabled: isSettled } }),
  );
  const photo = $derived(about.data);
  $effect(() => {
    if (photo) before.hadPlace = !!photo.place;
  });
  const place = $derived(photo?.place);

  const number = (value: number, digits = 1) =>
    value.toLocaleString(locale, { maximumFractionDigits: digits });
  const settings = $derived.by(() => {
    if (!photo) return "";
    const { aperture, exposure, iso, focalLength } = photo;
    const time =
      exposure && (exposure < 0.5 ? `1/${number(1 / exposure, 0)} s` : `${number(exposure)} s`);
    return [
      aperture && `ƒ/${number(aperture)}`,
      time,
      iso && `ISO ${iso}`,
      focalLength && `${focalLength} mm`,
    ]
      .filter(Boolean)
      .join(" · ");
  });
  const countries = new Intl.DisplayNames(locale, { type: "region" });
  const where = $derived.by(() => {
    if (!place?.town) return m.photo_far();
    const { name, country, kilometres } = place.town;
    const town = `${name}, ${countries.of(country) ?? country}`;
    return kilometres > 15 ? m.photo_near({ town }) : town;
  });
  const address = $derived.by(() => {
    if (!place) return undefined;
    const [lat, lon] = [place.latitude.toFixed(5), place.longitude.toFixed(5)];
    return `https://www.openstreetmap.org/?mlat=${lat}&mlon=${lon}#map=15/${lat}/${lon}`;
  });

  /** Half of what the map shows from north to south, in degrees: a day's drive. */
  const FAR = 2.5;
  const land = createQuery(() => ({
    queryKey: ["land", place?.latitude, place?.longitude],
    queryFn: async () => {
      const { around } = await import("./world.ts");
      return around(place!.latitude, place!.longitude, FAR * 4);
    },
    enabled: !!place,
    staleTime: Infinity,
  }));
</script>

{#snippet fact(name: string, value?: string | null, more?: string | null)}
  {#if value}
    <dt class="text-mute">{name}</dt>
    <dd class="wrap-anywhere">
      <bdi>{value}</bdi>
      {#if more}<bdi class="block text-mute">{more}</bdi>{/if}
    </dd>
  {/if}
{/snippet}

{#if photo}
  {@render fact(m.photo_taken(), photo.takenAt && exactly(photo.takenAt))}
  {@render fact(m.photo_camera(), photo.camera ?? settings, photo.camera && settings)}
  {#if photo.width && photo.height}
    {@render fact(m.photo_size(), `${photo.width} × ${photo.height}`)}
  {/if}
  {#if place}
    <dt class="sr-only">{m.place()}</dt>
    <dd class="col-span-2 mt-1">
      <!-- Only whoever wants to see every street asks somebody else for them. -->
      <a
        href={address}
        target="_blank"
        rel="noreferrer noopener"
        class="block overflow-hidden rounded-card border border-line hover:border-accent"
      >
        <svg
          viewBox="{-2 * FAR} {-FAR} {4 * FAR} {2 * FAR}"
          preserveAspectRatio="xMidYMid slice"
          class="block h-40 w-full bg-selected"
          role="img"
          aria-label={m.photo_map()}
        >
          <path
            d={land.data}
            vector-effect="non-scaling-stroke"
            class="fill-paper stroke-field/60"
            stroke-width="1"
          />
          <circle r="0.32" class="fill-accent/25" />
          <circle r="0.13" class="fill-accent stroke-paper" stroke-width="0.04" />
        </svg>
        <span class="block bg-paper px-3 py-2">
          <bdi class="block font-medium">{where}</bdi>
          <span class="flex items-center gap-1.5 text-accent">
            {m.photo_open_map()}
            <ExternalLink size={15} strokeWidth={1.75} aria-hidden="true" />
          </span>
        </span>
      </a>
    </dd>
  {/if}
{:else if !about.error}
  <!-- In the shape of what comes, so nothing jumps from one photo to the next. -->
  {#each [m.photo_taken(), m.photo_camera(), m.photo_size()] as name, at (name)}
    <dt class="text-mute">{name}</dt>
    <dd class={["skeleton-now", at === 1 && "min-h-[2.8em]"]}>
      <span class="bone mt-1.5 h-2.5 w-4/5"></span>
    </dd>
  {/each}
  {#if before.hadPlace}
    <dd class="skeleton-now col-span-2 mt-1"><span class="bone h-56 rounded-card!"></span></dd>
  {/if}
{/if}
