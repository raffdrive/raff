<script module>
  /** The next film is as loud as the one before. */
  const sound = { volume: 1, muted: false };
</script>

<script lang="ts">
  import "@videojs/html/video/player";
  import "@videojs/html/ui/buffering-indicator";
  import "@videojs/html/ui/container";
  import "@videojs/html/ui/controls";
  import "@videojs/html/ui/controls-content";
  import "@videojs/html/ui/fullscreen-button";
  import "@videojs/html/ui/gesture";
  import "@videojs/html/ui/hotkey";
  import "@videojs/html/ui/mute-button";
  import "@videojs/html/ui/pip-button";
  import "@videojs/html/ui/play-button";
  import "@videojs/html/ui/playback-rate-button";
  import "@videojs/html/ui/seek-indicator";
  import "@videojs/html/ui/seek-indicator-value";
  import "@videojs/html/ui/slider-buffer";
  import "@videojs/html/ui/slider-fill";
  import "@videojs/html/ui/slider-preview";
  import "@videojs/html/ui/slider-thumb";
  import "@videojs/html/ui/slider-thumbnail";
  import "@videojs/html/ui/slider-track";
  import "@videojs/html/ui/slider-value";
  import "@videojs/html/ui/status-announcer";
  import "@videojs/html/ui/time";
  import "@videojs/html/ui/time-slider";
  import "@videojs/html/ui/volume-slider";
  import Maximize from "@lucide/svelte/icons/maximize";
  import Minimize from "@lucide/svelte/icons/minimize";
  import Pause from "@lucide/svelte/icons/pause";
  import PictureInPicture from "@lucide/svelte/icons/picture-in-picture-2";
  import Play from "@lucide/svelte/icons/play";
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import Volume2 from "@lucide/svelte/icons/volume-2";
  import VolumeX from "@lucide/svelte/icons/volume-x";
  import type { Snippet } from "svelte";
  import { m } from "#lib/paraglide/messages.js";
  import { type Film, play, scenesOf } from "./film.ts";

  let {
    original,
    converted,
    start,
    poster,
    scenes,
    cover,
    onfail,
  }: Pick<Film, "original" | "converted" | "start" | "onfail"> & {
    poster?: string;
    /** The picture with moments of the film. */
    scenes?: string;
    /** Only a song has one. It is always there, and so are the buttons. */
    cover?: Snippet;
  } = $props();

  let isConverted = $state(false);
  let isLost = $state(false);
  let is = $state.raw({ paused: true, ended: false, muted: false, playbackRate: 1 });
  /**
   * It stands still although it should play. Soon the buttons are back, and the line shows that it is
   * working on it. After a while somebody also wants to know why.
   */
  let waits = $state<"no" | "short" | "long">("no");
  let timers: ReturnType<typeof setTimeout>[] = [];
  function goOn() {
    timers.forEach(clearTimeout);
    waits = "no";
  }
  function wait() {
    goOn();
    timers = [setTimeout(() => (waits = "short"), 500), setTimeout(() => (waits = "long"), 4000)];
  }
  /** Making them is work for the server, so they come with the first look at the film. */
  let moments = $state.raw<Awaited<ReturnType<typeof scenesOf>>>();
  let isAsked = false;
  async function look() {
    const { duration } = film ?? {};
    if (isAsked || !scenes || !duration || !Number.isFinite(duration)) return;
    isAsked = true;
    moments = await scenesOf(scenes, duration).catch(() => undefined);
  }
  let film: HTMLMediaElement | undefined;
  type At = { currentTarget: HTMLMediaElement };
  function see({ currentTarget: { paused, ended, muted, playbackRate } }: At) {
    is = { paused, ended, muted, playbackRate };
  }
  const load = (media: HTMLMediaElement) => {
    film = media;
    Object.assign(media, sound);
    const stop = play(media, {
      original,
      converted,
      start,
      onconvert: () => (isConverted = true),
      onlost: (now) => (isLost = now),
      onfail,
    });
    return () => {
      goOn();
      stop();
    };
  };
  const media = {
    preload: "metadata",
    onwaiting: wait,
    onplaying: () => (goOn(), void look()),
    onplay: see,
    onpause: (event: At) => (goOn(), see(event)),
    onended: see,
    onseeked: see,
    onratechange: see,
    onvolumechange: (event: At) => {
      const { volume, muted } = event.currentTarget;
      Object.assign(sound, { volume, muted });
      see(event);
    },
  } as const;
  /** The player says it to a screen reader, and the mouse shows the same. */
  const named = (label: string) => ({ label, title: label });

  const playing = $derived(
    is.ended ? m.film_play_again() : is.paused ? m.film_play() : m.film_pause(),
  );

  const button =
    "group grid h-11.5 min-w-11.5 shrink-0 place-items-center rounded-control hover:bg-current/15 [&[hidden]]:hidden";
  const track = "relative block h-1 w-full overflow-hidden rounded-progress bg-current/30";
  const thumb =
    "absolute left-(--media-slider-fill) size-3.5 -translate-x-1/2 rounded-full bg-current";
  const icon = { size: 21, strokeWidth: 1.75, "aria-hidden": "true" } as const;
</script>

<video-player class="contents">
  <media-container
    class={[
      "absolute inset-0 overflow-hidden outline-offset-[-3px] select-none has-[media-controls-content:not([data-visible])]:cursor-none",
      cover
        ? "grid grid-cols-1 content-center-safe justify-items-center overflow-y-auto p-6"
        : "bg-night text-white outline-white **:outline-white",
    ]}
  >
    {#if cover}
      {@render cover()}
      <!-- svelte-ignore a11y_media_has_caption (it is somebody's own song) -->
      <audio {...media} {@attach load}></audio>
    {:else}
      <!-- svelte-ignore a11y_media_has_caption (it is somebody's own film) -->
      <video
        {...media}
        {poster}
        playsinline
        class="absolute inset-0 size-full"
        {@attach load}
      ></video>
    {/if}

    <media-controls visibility={cover || waits !== "no" ? "always" : "auto"} class="contents">
      <media-controls-content
        dir="ltr"
        class={[
          "grid w-full grid-cols-1 gap-1 transition-opacity",
          cover
            ? "max-w-120 pt-6"
            : "absolute bottom-0 bg-linear-to-t from-night/85 to-transparent px-3 pt-16 pb-[calc(0.5rem+var(--safe-bottom))] not-data-visible:pointer-events-none not-data-visible:not-has-focus-visible:opacity-0 tablet:px-5",
        ]}
      >
        {#if isLost && (is.paused || waits !== "no")}
          <p role="status" class="px-2 text-balance">{m.film_lost()}</p>
        {:else if waits === "long" && isConverted}
          <p role="status" class="px-2 text-balance">{m.film_converting()}</p>
        {/if}
        <!-- svelte-ignore a11y_no_static_element_interactions (it says itself that it is a slider) -->
        <media-time-slider
          step={10}
          onpointerenter={look}
          class="group relative flex h-11 cursor-pointer items-center px-2"
        >
          <media-slider-track class={track}>
            <media-slider-buffer
              class="absolute inset-y-0 left-0 w-(--media-slider-buffer) bg-current/30"
            ></media-slider-buffer>
            <media-slider-fill
              class="absolute inset-y-0 left-0 w-(--media-slider-fill) bg-current"
            ></media-slider-fill>
            <media-buffering-indicator
              class="absolute inset-0 hidden bg-current/70 data-visible:block data-visible:skeleton-now"
            ></media-buffering-indicator>
          </media-slider-track>
          <media-slider-thumb class={thumb}></media-slider-thumb>
          <!-- It stays inside of the line, so that nothing of it is cut off. -->
          <media-slider-preview
            class="bottom-full grid justify-items-center gap-1 opacity-0 group-data-dragging:opacity-100 group-data-pointing:opacity-100"
          >
            {#if moments}
              <media-slider-thumbnail
                thumbnails={moments}
                class="max-h-45 max-w-45 rounded-icon border border-white/40 bg-night"
              ></media-slider-thumbnail>
            {/if}
            <media-slider-value
              type="pointer"
              class="rounded-icon bg-night px-2 py-1 text-small text-white"
            ></media-slider-value>
          </media-slider-preview>
        </media-time-slider>
        <div class="flex flex-wrap items-center">
          <media-play-button {...named(playing)} class={button}>
            <Play {...icon} class="hidden group-data-paused:not-group-data-ended:block" />
            <Pause {...icon} class="group-data-paused:hidden" />
            <RotateCcw {...icon} class="hidden group-data-ended:block" />
          </media-play-button>
          <media-mute-button {...named(is.muted ? m.film_unmute() : m.film_mute())} class={button}>
            <Volume2 {...icon} class="group-data-muted:hidden" />
            <VolumeX {...icon} class="hidden group-data-muted:block" />
          </media-mute-button>
          <media-volume-slider
            class="relative flex h-11.5 w-20 cursor-pointer items-center max-tablet:hidden [&[hidden]]:hidden"
          >
            <media-slider-track class={track}>
              <media-slider-fill
                class="absolute inset-y-0 left-0 w-(--media-slider-fill) bg-current"
              ></media-slider-fill>
            </media-slider-track>
            <media-slider-thumb class={thumb}></media-slider-thumb>
          </media-volume-slider>
          <span class="ms-3 flex gap-1 text-small">
            <media-time type="current"></media-time>
            <span aria-hidden="true">/</span>
            <media-time type="duration"></media-time>
          </span>
          <span class="ms-auto"></span>
          {#if !cover}
            <!-- It comes late, and pushes nothing there. -->
            <media-pip-button {...named(m.film_small())} class={[button, "max-tablet:hidden"]}>
              <PictureInPicture {...icon} />
            </media-pip-button>
          {/if}
          <media-playback-rate-button
            rates="1 1.25 1.5 2 0.5"
            {...named(m.film_speed({ rate: is.playbackRate }))}
            class={[button, "px-2 font-semibold after:content-[attr(data-rate)_'×']"]}
          ></media-playback-rate-button>
          {#if !cover}
            <media-fullscreen-button {...named(m.film_full())} class={button}>
              <Maximize {...icon} class="group-data-fullscreen:hidden" />
              <Minimize {...icon} class="hidden group-data-fullscreen:block" />
            </media-fullscreen-button>
          {/if}
        </div>
      </media-controls-content>
      {#if !cover}
        <media-play-button
          {...named(playing)}
          class="group absolute top-1/2 left-1/2 grid size-18 -translate-1/2 place-items-center rounded-full bg-night/70 data-started:hidden"
        >
          <Play size={32} strokeWidth={1.75} class="translate-x-0.5" aria-hidden="true" />
        </media-play-button>
        <media-gesture type="tap" action="togglePaused" pointer="mouse"></media-gesture>
        <media-gesture type="tap" action="toggleControls" pointer="touch"></media-gesture>
        <media-gesture type="doubletap" action="toggleFullscreen" pointer="mouse"></media-gesture>
        <media-gesture
          type="doubletap"
          action="seekStep"
          value={-10}
          pointer="touch"
          region="left"
        ></media-gesture>
        <media-gesture
          type="doubletap"
          action="seekStep"
          value={10}
          pointer="touch"
          region="right"
        ></media-gesture>
      {/if}
    </media-controls>
    <media-seek-indicator
      aria-hidden="true"
      class="pointer-events-none absolute top-1/2 -translate-y-1/2 rounded-control bg-night/70 px-4 py-2 text-white data-[direction=backward]:left-[15%] data-[direction=forward]:right-[15%] [&[hidden]]:hidden"
    >
      <media-seek-indicator-value></media-seek-indicator-value>
    </media-seek-indicator>
    <media-status-announcer class="sr-only"></media-status-announcer>

    <!-- Everywhere, because there is only one. The arrows go to the next file until somebody is in it. -->
    <media-hotkey keys="Space" action="togglePaused" target="document"></media-hotkey>
    <media-hotkey keys="m" action="toggleMuted" target="document"></media-hotkey>
    <media-hotkey keys="f" action="toggleFullscreen" target="document"></media-hotkey>
    <media-hotkey keys="ArrowLeft" action="seekStep" value={-10}></media-hotkey>
    <media-hotkey keys="ArrowRight" action="seekStep" value={10}></media-hotkey>
    <media-hotkey keys="ArrowUp" action="volumeStep" value={0.1}></media-hotkey>
    <media-hotkey keys="ArrowDown" action="volumeStep" value={-0.1}></media-hotkey>
  </media-container>
</video-player>
