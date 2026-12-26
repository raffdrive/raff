<script lang="ts">
  import Folder from "#lib/files/Folder.svelte";

  let { data } = $props();
</script>

<Folder id={data.folder} />
