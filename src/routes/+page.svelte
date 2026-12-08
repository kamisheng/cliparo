<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";

  let pingText = $state("");

  onMount(async () => {
    pingText = await invoke<string>("ping");
  });
</script>

<main>
  <h1>Cliparo</h1>
  <p>菜单栏常驻。按 Cmd+Shift+V 打开剪贴板面板。</p>
  <p class="muted">{pingText}</p>
</main>

<style>
  main {
    display: grid;
    place-content: center;
    height: 100vh;
    gap: 6px;
    background: #0b0b0c;
    color: #f4f4f5;
    text-align: center;
  }

  h1 {
    margin: 0;
    font-size: 22px;
  }

  p {
    margin: 0;
    font-size: 13px;
    color: #a1a1aa;
  }

  .muted {
    color: #52525b;
    font-size: 11px;
  }
</style>
