<script lang="ts">
  import Logo from "#lib/ui/Logo.svelte";

  let { children } = $props();
</script>

<!-- The same blue bar as inside, still without places. -->
<div class="flex min-h-dvh flex-col tablet:flex-row">
  <div class="flex bg-bar px-4 py-3 tablet:w-26 tablet:justify-center tablet:py-5">
    <Logo />
  </div>
  <main class="flex flex-1 justify-center px-4 py-8 tablet:items-center">
    <div class="w-full max-w-100">
      {@render children()}
    </div>
  </main>
</div>
