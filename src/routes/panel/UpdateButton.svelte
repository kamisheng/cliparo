<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";

  let { night }: { night: boolean } = $props();

  type Update = {
    version: string;
    phase: "available" | "downloading" | "installing" | "failed";
    percent: number | null;
  };

  let update = $state<Update | null>(null);
  const busy = $derived(update?.phase === "downloading" || update?.phase === "installing");
  const failed = $derived(update?.phase === "failed");
  const label = $derived.by(() => {
    if (!update) return "";
    if (failed) return "重试更新";
    if (update.phase === "installing") return "正在安装";
    if (update.phase === "downloading") {
      return update.percent == null ? "正在下载" : `下载 ${update.percent}%`;
    }
    return `更新 ${update.version}`;
  });

  onMount(() => {
    let received = false;
    const listener = listen<Update | null>("clip://update-status", ({ payload }) => {
      received = true;
      update = payload;
    });
    // 先监听再取快照，避免窗口重载时回退到上一次进度。
    void listener.then(() => invoke<Update | null>("get_update_status")).then((current) => {
      if (!received) update = current;
    }).catch(() => {});
    return () => { void listener.then((remove) => remove()); };
  });

  async function install() {
    if (!update || busy) return;
    const { version } = update;
    update = { phase: "downloading", version, percent: null };
    try {
      await invoke("install_update", { version });
    } catch {
      const fallback: Update = { phase: "failed", version, percent: null };
      update = await invoke<Update | null>("get_update_status").catch(() => fallback);
    }
  }
</script>

{#if update}
  <button
    class="update"
    class:night
    class:failed
    disabled={busy}
    aria-live="polite"
    aria-label={busy ? label : `${failed ? "重试" : ""}更新至 ${update.version} 并重启`}
    title={failed ? "更新失败，点击重试。若仍失败，请检查网络或安装位置。" : `Cliparo ${update.version} · 验证通过后安装并重启`}
    onclick={install}
  >
    {#if busy}
      <svg class="meter" viewBox="0 0 18 18" aria-hidden="true">
        <circle cx="9" cy="9" r="7" opacity=".22" />
        <circle cx="9" cy="9" r="7" pathLength="100" stroke-dasharray={`${update.percent ?? 30} 100`} />
      </svg>
    {:else}
      <svg viewBox="0 0 18 18" aria-hidden="true">
        {#if failed}
          <path d="M3.5 7a6 6 0 1 1 0 4M3.5 3v4h4" />
        {:else}
          <path d="M9 2.5v9m-3.5-3.6L9 11.5l3.5-3.6M3 12.5v1A1.5 1.5 0 0 0 4.5 15h9a1.5 1.5 0 0 0 1.5-1.5v-1" />
        {/if}
      </svg>
    {/if}
    <span>{label}</span>
  </button>
{/if}

<style>
  .update {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 5px;
    padding: 0 10px 0 8px;
    min-width: 92px;
    max-width: 126px;
    height: 30px;
    border: 0;
    border-radius: 11px;
    color: #064f46;
    background: linear-gradient(165deg, #d0f9ecf2, #a1e4d4ed);
    box-shadow: inset 0 1px 1px #ffffff85, inset 0 0 0 .5px #165e5230, 0 1px 2px #09231c14;
    font: 600 12px/1 system-ui, sans-serif;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    transition: filter 140ms, transform 180ms;
  }

  .night {
    background: linear-gradient(165deg, #20584f, #13403e);
    box-shadow: inset 0 1px 1px #ffffff24, inset 0 0 0 .5px #7eeed440;
    color: #afffea;
  }

  .failed {
    color: #713500;
    background: #ffe3bc;
  }

  .night.failed {
    color: #ffe3bc;
    background: #603c26;
  }

  .update:disabled { cursor: progress; opacity: 1; }
  .update:enabled:hover { filter: brightness(1.08); }
  .update:enabled:active { transform: scale(.95); }
  .update:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  svg {
    flex: none;
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-width: 1.7;
  }

  .meter { transform: rotate(-90deg); }

  @media (prefers-reduced-motion: reduce) {
    .update { transition: none; }
    .update:enabled:active { transform: none; }
  }
</style>
