<script lang="ts">
  let { children } = $props();
</script>

{@render children()}

<style>
  :global(html),
  :global(body) {
    margin: 0;
    padding: 0;
    width: 100%;
    height: 100%;
    background: transparent;
    overflow: hidden;
    font-family:
      -apple-system, BlinkMacSystemFont, "SF Pro Text", "PingFang SC",
      "Helvetica Neue", sans-serif;
    -webkit-font-smoothing: antialiased;
    user-select: none;
  }
</style>
