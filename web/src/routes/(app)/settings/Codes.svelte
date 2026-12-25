<script lang="ts">
  import Smartphone from "@lucide/svelte/icons/smartphone";
  import { encode } from "uqr";
  import { createNewCodes, createTurnCodesOff, createTurnCodesOn } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Copy from "#lib/ui/Copy.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import Row from "#lib/ui/Row.svelte";

  let { isOn, left }: { isOn: boolean; left: number } = $props();

  let code = $state("");
  const prepare = createNewCodes();
  const turnOn = createTurnCodesOn();
  const turnOff = createTurnCodesOff();
  let turningOff = $state(false);

  function close() {
    prepare.reset();
    turnOn.reset();
    code = "";
  }

  /** One square of the QR code after the other, as one shape. */
  function draw(url: string) {
    const { data, size } = encode(url, { border: 2 });
    const squares = data.flatMap((line, y) =>
      line.map((on, x) => (on ? `M${x} ${y}h1v1h-1z` : "")),
    );
    return { size, shape: squares.join("") };
  }
  const picture = $derived(prepare.data && draw(prepare.data.url));
</script>

<Row
  icon={Smartphone}
  name={m.codes()}
  text={isOn ? m.codes_on({ left }) : m.codes_off()}
  error={prepare.error}
>
  {#if isOn}
    <Button
      look="plain"
      aria-label="{m.turn_off()}: {m.codes()}"
      onclick={() => (turningOff = true)}
    >
      {m.turn_off()}
    </Button>
  {:else}
    <Button
      look="plain"
      aria-label="{m.set_up()}: {m.codes()}"
      busy={prepare.isPending}
      onclick={() => prepare.mutate()}
    >
      {m.set_up()}
    </Button>
  {/if}

  {#if turningOff}
    <Dialog title={m.codes_off_title()} onclose={() => (turningOff = false)}>
      <Form
        button={m.turn_off()}
        busy={turnOff.isPending}
        error={turnOff.error}
        onsend={() => turnOff.mutate(undefined, { onSuccess: () => (turningOff = false) })}
        oncancel={() => (turningOff = false)}
      >
        <p>{m.codes_off_text()}</p>
      </Form>
    </Dialog>
  {/if}
  {#if turnOn.data}
    <Dialog title={m.recovery_title()} onclose={close} stays>
      <p class="mb-4 text-mute">{m.recovery_text()}</p>
      <Copy text={turnOn.data.recoveryCodes.join("\n")} label={m.recovery_title()} />
      <div class="mt-5 grid">
        <Button look="main" onclick={close}>{m.recovery_saved()}</Button>
      </div>
    </Dialog>
  {:else if prepare.data && picture}
    <Dialog title={m.codes_title()} onclose={close}>
      <p class="mb-4 text-mute">{m.codes_scan()}</p>
      <svg
        viewBox="0 0 {picture.size} {picture.size}"
        class="mx-auto w-[min(13rem,100%)] rounded-control"
        shape-rendering="crispEdges"
        role="img"
        aria-label={m.codes_picture()}
      >
        <!-- Black on white in dark mode too, because not every app reads the opposite. -->
        <path d="M0 0h{picture.size}v{picture.size}H0z" fill="#fff" />
        <path d={picture.shape} fill="#000" />
      </svg>
      <p class="mt-4 mb-1.5 text-mute">{m.codes_by_hand()}</p>
      <div class="mb-5"><Copy text={prepare.data.secret} label={m.codes_by_hand()} /></div>
      <Form
        button={m.turn_on()}
        busy={turnOn.isPending}
        error={turnOn.error}
        onsend={() => turnOn.mutate({ data: { secret: prepare.data!.secret, code } })}
        oncancel={close}
      >
        <Field
          label={m.code()}
          inputmode="numeric"
          autocomplete="one-time-code"
          required
          bind:value={code}
        />
      </Form>
    </Dialog>
  {/if}
</Row>
