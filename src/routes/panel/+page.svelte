<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";

  import { COLS, GAP, TILE, panelLayout, previewPosition } from "./geometry.js";
  import ThemeSwitch from "./ThemeSwitch.svelte";
  import UpdateButton from "./UpdateButton.svelte";
  import { BLEED, REST, liquidCards, type Lens } from "./liquid";

  type Item = {
    id: number;
    kind: string;
    text: string | null;
    preview: string;
    createdAt: number;
    pinned: boolean;
  };

  /** 文件缩略图加载进度 */
  type FileProgress = {
    loaded: number;
    total: number;
    phase: "read" | "decode" | "done";
  };

  /** 面板最多显示 10 条 */
  const MAX_ITEMS = 10;
  let viewportWidth = $state(1280);
  let viewportHeight = $state(800);
  let reducedMotion = $state(false);
  let reducedTransparency = $state(false);
  let material = $state<"glass" | "blur" | "plain">("plain");

  const themeKey = "cliparo.panel.theme";
  let isWindows = $state(false);
  let systemDark = $state(false);
  let preferredTheme = $state<"light" | "dark" | null>(null);
  const night = $derived(preferredTheme ? preferredTheme === "dark" : systemDark);

  function toggleTheme() {
    preferredTheme = night ? "light" : "dark";
    localStorage.setItem(themeKey, preferredTheme);
    focusSearch();
  }

  const liquid = $derived((isWindows || material === "glass") && !reducedTransparency);
  let items = $state<Item[]>([]);
  let query = $state("");
  let resultsQuery = $state("");
  let searching = $state(false);
  let searchFailed = $state(false);
  let hasMore = $state(false);
  let composing = false;
  let confirmAfterSearch = false;
  let selected = $state(0);
  let searchEl = $state<HTMLInputElement | undefined>();
  /** 内容舞台 */
  let stageEl = $state<HTMLElement | undefined>();
  /** 舞台在窗口内的逻辑偏移 */
  type PanelPosition = {
    triggerId?: number | null;
    stageX: number;
    stageY: number;
    workArea?: [number, number, number, number] | null;
  };
  let workArea = $state<PanelPosition["workArea"]>();
  let stageX = $state(0);
  let stageY = $state(0);
  /** 面板是否已显示 */
  let shown = $state(false);
  let triggerId: number | null = null;
  /** 首次拉取数据期间显示骨架屏 */
  let loading = $state(false);
  /** 生成式噪声贴图 */
  let noiseTex = $state("");
  /** 缩略图取不到的条目 */
  let thumbMiss = $state<Record<number, boolean>>({});
  /** 悬停大图取不到 */
  let previewFailed = $state(false);

  let pointedItemId = $state<number | null>(null);
  let wheelDistance = 0;
  let lastWheel = 0;
  let lastWheelStep = 0;
  let hoverId = $state<number | null>(null);
  const layout = $derived(panelLayout(viewportWidth, viewportHeight, stageX, stageY, workArea));
  const hoverIndex = $derived(items.findIndex((item) => item.id === hoverId));
  const card = $derived(previewPosition(hoverIndex, layout.preview));
  let thumbs = $state<Record<number, string>>({});
  /** 文件图标，key 为文件路径 */
  let fileIcons = $state<Record<string, string>>({});
  /** 图片文件的内容缩略图，key 为文件路径 */
  let fileImages = $state<Record<string, string>>({});
  /** 图片文件加载进度，key 为文件路径 */
  let fileProgress = $state<Record<string, FileProgress>>({});
  /** 正在加载中的图片文件缩略图：path -> Promise */
  const fileImageLoads = new Map<string, Promise<string | null>>();
  let menu = $state<{ item: Item; x: number; y: number } | null>(null);
  let removing = $state(false);
  let removeError = $state(false);
  let removeButton = $state<HTMLButtonElement>();
  let fullText = $state<string | null>(null);
  let hoverTimer: ReturnType<typeof setTimeout> | undefined;
  let leaveTimer: ReturnType<typeof setTimeout> | undefined;
  /** 文本大预览节点 */
  let pvTextEl = $state<HTMLDivElement | undefined>();
  /** 边界回弹的当前位移 */
  let pvPull = $state(0);

  /** 回弹状态机：静止 / 手指拉出中 / 弹回中 */
  type PvMode = "rest" | "drag" | "spring";
  let pvMode: PvMode = "rest";
  /** 拉出的累计滚动量（未经橡皮筋曲线） */
  let pvOverscroll = 0;
  /** 位移速度，px/ms */
  let pvVelocity = 0;
  let pvRaf = 0;
  let pvLastEdgeAt = 0;
  let pvSpringLast = 0;

  const hovered = $derived(items.find((item) => item.id === hoverId) ?? null);
  const bigImage = $derived(hovered?.kind === "image" ? thumbs[hovered.id]
    : hovered && hasImagePreview(hovered) ? fileImages[filePath(hovered)] : null);

  const ready = $derived(shown && !loading && !searching && !menu && !removing);

  // 每次布局只测量一次静止的点击区域。动画只更新正在变形的玻璃，
  // 上一帧未完成时合并中间帧，避免原生层排队追赶卡片。
  const glassLayout = $derived({
    layout,
    viewportWidth,
    count: loading ? MAX_ITEMS : items.length,
    preview: hoverIndex,
    plain: reducedTransparency,
    liquid,
  });
  let glassUpdate = Promise.resolve();
  let lenses = new Map<HTMLElement, Lens>();
  let refreshGlass: (() => void) | undefined;

  function syncLenses(next: Map<HTMLElement, Lens>) {
    lenses = next;
    refreshGlass?.();
  }

  $effect(() => {
    const root = stageEl;
    if (!root || (!loading && !shown)) return;
    const frame = glassLayout;
    const scale = frame.layout.scale;
    const elements = frame.plain ? [] : root.querySelectorAll<HTMLElement>("[data-glass]");
    const slots = Array.from(elements, (el) => ({ el, rect: el.getBoundingClientRect() }));
    let stale = false, queued = false;
    refreshGlass = () => {
      if (queued) return;
      queued = true;
      glassUpdate = glassUpdate.then(async () => {
        queued = false;
        if (stale) return;
        const panes = slots.map(({ el, rect }) => {
          const lens = frame.liquid ? lenses.get(el) : undefined;
          const width = lens ? lens.width * scale : rect.width;
          const height = lens ? lens.height * scale : rect.height;
          const radius = Math.min((lens?.radius ?? Number(el.dataset.glass)) * scale, width / 2, height / 2);
          const x = Math.max(0, rect.x + (lens?.x ?? 0) * scale);
          const y = Math.max(0, rect.y + (lens?.y ?? 0) * scale);
          return { x, y, width, height, radius };
        });
        const applied = await invoke<typeof material>("sync_panel_glass", {
          panes,
          viewportWidth: frame.viewportWidth,
        }).catch(() => "plain" as const);
        if (!stale) material = applied;
      });
    };
    refreshGlass();
    return () => { stale = true; refreshGlass = undefined; };
  });

  function reflect(event: PointerEvent) {
    if (reducedMotion || reducedTransparency) return;
    const el = event.currentTarget as HTMLElement;
    const rect = el.getBoundingClientRect();
    const x = (event.clientX - rect.left) / rect.width;
    const y = (event.clientY - rect.top) / rect.height;
    el.style.setProperty("--light-x", x * 100 + "%");
    el.style.setProperty("--light-y", y * 100 + "%");
  }

  let unlisteners: UnlistenFn[] = [];
  let loadSeq = 0;
  let showSeq = 0;
  let debounceTimer: ReturnType<typeof setTimeout> | undefined;
  let focusTimer: ReturnType<typeof setTimeout> | undefined;

  const nextFrame = () =>
    new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

  /** 等一帧绘制；rAF 被隐藏窗口节流时用定时器兜底，避免卡住。 */
  const nextPaint = (timeout = 50) =>
    Promise.race([
      nextFrame(),
      new Promise<void>((resolve) => setTimeout(resolve, timeout)),
    ]);

  /** 生成骨架屏用的噪声贴图。 */
  function hash2(x: number, y: number, seed: number) {
    let h = x * 374761393 + y * 668265263 + seed * 2147483647;
    h = (h ^ (h >>> 13)) * 1274126177;
    return ((h ^ (h >>> 16)) >>> 0) / 4294967295;
  }

  function valueNoise(x: number, y: number, seed: number) {
    const xi = Math.floor(x);
    const yi = Math.floor(y);
    const xf = x - xi;
    const yf = y - yi;
    const u = xf * xf * (3 - 2 * xf);
    const v = yf * yf * (3 - 2 * yf);
    const a = hash2(xi, yi, seed);
    const b = hash2(xi + 1, yi, seed);
    const c = hash2(xi, yi + 1, seed);
    const d = hash2(xi + 1, yi + 1, seed);
    return (a * (1 - u) + b * u) * (1 - v) + (c * (1 - u) + d * u) * v;
  }

  function fbm(x: number, y: number, seed: number) {
    return (
      valueNoise(x, y, seed) * 0.64 +
      valueNoise(x * 2.13, y * 2.13, seed + 31) * 0.36
    );
  }

  function makeNoiseTexture() {
    const size = 96;
    const canvas = document.createElement("canvas");
    canvas.width = size;
    canvas.height = size;
    const ctx = canvas.getContext("2d");
    if (!ctx) return "";

    const image = ctx.createImageData(size, size);
    const seed = 20261203;
    for (let y = 0; y < size; y++) {
      for (let x = 0; x < size; x++) {
        const n = fbm((x / size) * 3.4, (y / size) * 3.4, seed);
        const alpha = Math.min(1, Math.max(0, (n - 0.42) * 2.1));
        const index = (y * size + x) * 4;
        image.data[index] = 255;
        image.data[index + 1] = 255;
        image.data[index + 2] = 255;
        image.data[index + 3] = Math.round(alpha * 255);
      }
    }
    ctx.putImageData(image, 0, 0);
    return canvas.toDataURL();
  }

  async function load(q: string, preserveId?: number) {
    if (!shown || composing) return;
    const seq = ++loadSeq;
    try {
      const matches = await invoke<Item[]>("get_items", {
        query: q,
        limit: q.trim() ? MAX_ITEMS + 1 : MAX_ITEMS,
      });
      if (seq !== loadSeq) return;
      const next = matches.slice(0, MAX_ITEMS);
      const pointerIndex = items.findIndex((item) => item.id === pointedItemId);
      const moved = pointerIndex >= 0 && next[pointerIndex]?.id !== pointedItemId;
      if (moved || (hoverId != null && !next.some((item) => item.id === hoverId))) {
        onLeave();
      }
      resultsQuery = q.trim();
      hasMore = matches.length > MAX_ITEMS;
      searchFailed = false;
      items = next;
      selected = Math.max(0, next.findIndex((item) => item.id === preserveId));
    } catch (err) {
      if (seq !== loadSeq) return;
      console.error("加载历史失败", err);
      onLeave();
      items = [];
      selected = 0;
      hasMore = false;
      searchFailed = true;
    }
    loading = false;
    searching = false;
    reportSelection();
    if (confirmAfterSearch) {
      confirmAfterSearch = false;
      if (items[selected]) {
        void paste(items[selected]);
        return;
      }
    }
    previewQueue = items.filter((item) => item.kind === "image" || item.kind === "files");
    pumpPreviews();
  }

  let previewQueue: Item[] = [];
  const activePreviews = new Set<number>();

  function pumpPreviews() {
    while (shown && activePreviews.size < 2) {
      const preferred = items[selected]?.id;
      let index = previewQueue.findIndex((item) => item.id === preferred && !activePreviews.has(item.id));
      if (index < 0) index = previewQueue.findIndex((item) => !activePreviews.has(item.id));
      if (index < 0) return;
      const [item] = previewQueue.splice(index, 1);
      activePreviews.add(item.id);
      void loadPreviewAsset(item).catch((err) => {
        console.error("加载卡片预览失败", err);
        if (item.kind === "image" && shown && items.includes(item)) thumbMiss[item.id] = true;
      }).finally(() => {
        activePreviews.delete(item.id);
        pumpPreviews();
      });
    }
  }

  async function loadPreviewAsset(item: Item) {
    const visible = () => shown && items.includes(item);
    if (item.kind === "image") {
      if (thumbs[item.id] || thumbMiss[item.id]) return;
      const url = await invoke<string | null>("get_item_image", { itemId: item.id, size: 512 });
      if (!visible()) return;
      if (url) thumbs[item.id] = url;
      else thumbMiss[item.id] = true;
      return;
    }

    const path = filePath(item);
    if (!path || fileImages[path] || fileIcons[path]) return;
    if (isImageFile(item)) {
      const url = await loadFileImageOnce(path);
      if (!visible()) return;
      if (url) {
        fileImages[path] = url;
        return;
      }
    }
    const icon = await invoke<string | null>("get_file_icon", { path, size: 128 });
    if (icon && visible()) fileIcons[path] = icon;
  }

  function loadFileImageOnce(path: string): Promise<string | null> {
    const existing = fileImageLoads.get(path);
    if (existing) return existing;

    const task = invoke<string | null>("get_file_image", { path, size: 512 })
      .catch((err) => {
        console.error("加载图片文件失败", err);
        return null;
      })
      .finally(() => {
        fileImageLoads.delete(path);
      });

    fileImageLoads.set(path, task);
    return task;
  }

  const IMAGE_EXTS = new Set([
    "PNG", "JPG", "JPEG", "GIF", "WEBP", "HEIC", "BMP", "TIFF", "TIF", "AVIF",
  ]);

  function isImageFile(item: Item): boolean {
    return item.kind === "files" && IMAGE_EXTS.has(fileExt(item));
  }

  /** 图片文件已拿到内容缩略图时，整块按图片渲染。 */
  function hasImagePreview(item: Item): boolean {
    return isImageFile(item) && !!fileImages[filePath(item)];
  }

  function progressOf(item: Item): FileProgress | undefined {
    return fileProgress[filePath(item)];
  }

  function progressPct(progress: FileProgress): number {
    if (progress.phase === "decode") return 100;
    if (!progress.total) return 0;
    return Math.min(100, Math.round((progress.loaded / progress.total) * 100));
  }

  function progressStyle(item: Item): string | undefined {
    const progress = progressOf(item);
    if (!progress) return undefined;
    // 解码阶段没有细粒度进度，交给 CSS 做不定长滑动
    if (progress.phase !== "read") return undefined;
    return `width:${progressPct(progress)}%`;
  }

  function formatBytes(bytes: number): string {
    if (bytes >= 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024 / 1024).toFixed(1)} GB`;
    if (bytes >= 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
    if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
    return `${bytes} B`;
  }

  function filePaths(item: Item): string[] {
    return (item.text ?? "")
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean);
  }

  function filePath(item: Item): string {
    return filePaths(item)[0] ?? item.preview;
  }

  function fileName(item: Item): string {
    const path = filePath(item);
    return path.split(/[\\/]/).pop() || path;
  }

  function fileExt(item: Item): string {
    const name = fileName(item);
    const dot = name.lastIndexOf(".");
    return dot > 0 ? name.slice(dot + 1).toUpperCase() : "";
  }

  const FILE_TYPES: Record<string, string> = {
    PNG: "图片", JPG: "图片", JPEG: "图片", GIF: "图片", WEBP: "图片",
    HEIC: "图片", SVG: "图片", ICO: "图片", TIFF: "图片",
    MP4: "视频", MOV: "视频", AVI: "视频", MKV: "视频", WEBM: "视频",
    MP3: "音频", WAV: "音频", M4A: "音频", FLAC: "音频", AAC: "音频",
    PDF: "PDF 文档",
    DOC: "Word 文档", DOCX: "Word 文档",
    XLS: "Excel 表格", XLSX: "Excel 表格", CSV: "CSV 表格", NUMBERS: "表格",
    PPT: "演示文稿", PPTX: "演示文稿", KEY: "演示文稿",
    ZIP: "压缩包", RAR: "压缩包", "7Z": "压缩包", TAR: "压缩包", GZ: "压缩包",
    TXT: "文本", MD: "Markdown", JSON: "JSON", XML: "XML",
    JS: "JavaScript", TS: "TypeScript", PY: "Python", RS: "Rust",
    HTML: "网页", CSS: "样式表",
    APP: "应用程序", DMG: "磁盘映像", PKG: "安装包",
  };

  function fileTypeLabel(item: Item): string {
    const ext = fileExt(item);
    if (!ext) return "文件";
    return FILE_TYPES[ext] ?? `${ext} 文件`;
  }

  function fileCount(item: Item): number {
    return filePaths(item).length;
  }

  /** 类型行：加载中优先显示「大小 + 百分比」，让用户知道是在读大文件而不是卡住。 */
  function fileMetaText(item: Item): string {
    const progress = progressOf(item);
    if (progress) {
      const size = formatBytes(progress.total);
      if (progress.phase === "decode") return `处理中 · ${size}`;
      return `${size} · ${progressPct(progress)}%`;
    }

    const count = fileCount(item);
    return `${fileTypeLabel(item)}${count > 1 ? ` · ${count} 个` : ""}`;
  }

  function reportSelection() {
    // 滚轮选中的条目可以和鼠标下的卡片不同。松键时两者必须同时有效。
    const slot = ready && pointedItemId != null
      ? document.getElementById(`clip-${pointedItemId}`)
      : null;
    let card = null;
    if (slot) {
      const { x, y, width } = slot.getBoundingClientRect();
      const radius = Number(slot.dataset.glass) * layout.scale;
      card = { x, y, size: width, radius, viewportWidth };
    }
    void invoke("set_selection", { itemId: ready ? items[selected]?.id ?? 0 : 0, card });
  }

  function select(index: number) {
    if (!ready || !items.length) return;
    const next = Math.min(Math.max(index, 0), items.length - 1);
    if (next === selected) return;
    selected = next;
    reportSelection();
  }

  function closePanel() {
    resetPanel();
    void invoke("hide_panel");
  }

  let pasteInFlight = false;
  async function paste(item: Item | undefined) {
    if (!ready || !item || pasteInFlight) return;
    pasteInFlight = true;
    const seq = showSeq;
    try {
      await invoke("paste_item", { itemId: item.id });
      if (seq === showSeq) resetPanel();
    } catch (err) {
      console.error("粘贴失败", err);
    } finally {
      pasteInFlight = false;
    }
  }

  async function togglePin(item: Item, event: MouseEvent) {
    event.stopPropagation();
    if (!ready) return;
    const seq = showSeq;
    onLeave();
    try {
      await invoke("pin_item", { itemId: item.id, pinned: !item.pinned });
      if (seq === showSeq && ready) await load(query, item.id);
    } catch (err) {
      console.error("固定失败", err);
    }
  }

  async function openMenu(event: MouseEvent, item: Item) {
    event.preventDefault();
    if (!ready) return;
    const seq = showSeq;
    const slot = event.currentTarget as HTMLElement;
    const rect = slot.getBoundingClientRect();
    const x = event.clientX || rect.x + rect.width / 2;
    const y = event.clientY || rect.y + rect.height / 2;
    removeError = false;
    menu = { item, x: Math.max(0, Math.min(x, viewportWidth - 148)), y: Math.max(0, Math.min(y, viewportHeight - 52)) };
    onLeave();
    reportSelection();
    try {
      await invoke("disarm_release");
      await tick();
      if (seq === showSeq && menu?.item.id === item.id) removeButton?.focus();
    } catch {
      if (seq === showSeq) dismissMenu();
    }
  }

  function dismissMenu() {
    menu = null;
    removeError = false;
    focusSearch();
  }

  async function removeItem() {
    if (!menu || removing) return;
    const seq = showSeq;
    const id = menu.item.id;
    const index = items.findIndex((item) => item.id === id);
    const neighbor = items[index + 1] ?? items[index - 1];
    removing = true;
    try {
      await invoke("delete_item", { itemId: id });
      if (seq !== showSeq) return;
      delete thumbs[id];
      delete thumbMiss[id];
      await load(query, neighbor?.id);
      if (seq === showSeq) dismissMenu();
    } catch {
      if (seq === showSeq) removeError = true;
    } finally {
      if (seq === showSeq) {
        removing = false;
        reportSelection();
      }
    }
  }

  function onTileKeydown(event: KeyboardEvent, item: Item) {
    if (event.target !== event.currentTarget) return;
    if (event.key === "Enter" || event.key === " ") {
      event.stopPropagation();
      event.preventDefault();
      void paste(item);
    }
  }

  function cancelSearch() {
    ++loadSeq;
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = undefined;
    confirmAfterSearch = false;
  }

  function runSearch() {
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = undefined;
    void load(query, items[selected]?.id);
  }

  function onSearchInput() {
    cancelSearch();
    searching = true;
    if (pointedItemId == null) reportSelection();
    onLeave();
    if (!composing) debounceTimer = setTimeout(runSearch, 80);
  }

  function clearQuery() {
    if (!query) return;
    query = "";
    composing = false;
    onSearchInput();
    runSearch();
    focusSearch();
  }

  function isTriggerV(event: KeyboardEvent) {
    return event.code === "KeyV" || event.key.toLowerCase() === "v";
  }

  function onKeyup(event: KeyboardEvent) {
    if (triggerId === null) return;
    const control = event.key === "Control" && !event.ctrlKey;
    if (!control && !isTriggerV(event)) return;
    const generation = triggerId;
    triggerId = null;
    if (!menu) void invoke("release_panel_key", { generation, control });
  }

  function onKeydown(event: KeyboardEvent) {
    // Windows 已经为 Esc 释放了 Ctrl，首个落进 WebView 的连发也可能没有 repeat 标记。
    if (triggerId !== null && isTriggerV(event) && !event.ctrlKey && !event.altKey) {
      event.preventDefault();
      return;
    }
    if (menu) {
      if (event.key === "Escape" && !removing) dismissMenu();
      return;
    }
    if (!shown || composing || event.isComposing || event.defaultPrevented) return;
    if (event.target instanceof HTMLButtonElement && ["Enter", " "].includes(event.key)) return;
    // Windows 仍按着 Shift 时，数字键的 key 是符号，按物理键位选卡。
    const comboDigit = isWindows && (triggerId !== null || event.ctrlKey) && event.shiftKey && !event.altKey
      && /^Digit[0-9]$/.test(event.code);
    const digit = comboDigit ? event.code.slice(-1) : event.key;
    if (event.key.startsWith("Arrow") || /^[0-9]$/.test(digit)) hidePreview();

    // 按住热键时系统自动重复可能绕过全局钩子直接落到面板，吞掉触发组合键，
    // 避免 WebView 把它当成粘贴写进搜索框
    if (
      (event.ctrlKey || event.metaKey) &&
      event.shiftKey &&
      event.key.toLowerCase() === "v"
    ) {
      event.preventDefault();
      return;
    }

    const meta = event.metaKey || event.ctrlKey || event.altKey;

    switch (event.key) {
      case "Escape":
        event.preventDefault();
        closePanel();
        return;
      case "ArrowRight":
        event.preventDefault();
        select(selected + 1);
        return;
      case "ArrowLeft":
        event.preventDefault();
        select(selected - 1);
        return;
      case "ArrowDown":
        event.preventDefault();
        select(selected + COLS);
        return;
      case "ArrowUp":
        event.preventDefault();
        select(selected - COLS);
        return;
      case "Enter":
        event.preventDefault();
        if (event.repeat) return;
        if (loading || searching) {
          confirmAfterSearch = true;
          if (debounceTimer) runSearch();
        } else {
          void paste(items[selected]);
        }
        return;
    }

    if ((!meta || comboDigit) && query === "" && /^[0-9]$/.test(digit)) {
      const number = Number(digit);
      const index = number === 0 ? 9 : number - 1;
      if (index < items.length) {
        event.preventDefault();
        select(index);
      }
    }
  }

  /** 窗口出现或结果重排时也会触发 mouseenter，实际移动指针后再切换粘贴目标。 */
  function onTileMove(event: PointerEvent, item: Item, index: number) {
    if (!ready) return;
    if (!liquid) reflect(event);
    if (pointedItemId === item.id) return;
    pointedItemId = item.id;
    cancelLeave();
    selected = index;
    reportSelection();
    schedulePreview(item);
  }

  function onTileWheel(event: WheelEvent, item: Item, index: number) {
    // 按住 Ctrl+Shift+V 滚动时，WebView2 会同时报告 Ctrl 和 Shift。
    if (!ready || (event.ctrlKey && !isWindows)) return;
    // WebKit 可能把惯性滚动继续发给手势开始时的卡片。
    const slot = event.currentTarget as HTMLElement;
    if (!slot.contains(document.elementFromPoint(event.clientX, event.clientY))) return;
    // 按住 Shift 时，部分鼠标把纵向滚动送到横轴。
    const delta = Math.abs(event.deltaY) >= Math.abs(event.deltaX) ? event.deltaY : event.deltaX;
    if (!delta) return;
    event.preventDefault();
    if (pointedItemId !== item.id) {
      pointedItemId = item.id;
      cancelLeave();
      selected = index;
      reportSelection();
    }
    const now = event.timeStamp;
    if (now - lastWheel > 160 || delta * wheelDistance < 0) wheelDistance = 0;
    lastWheel = now;
    wheelDistance += delta;
    // 鼠标的一格只走一张。触控板的细小位移先累积，避免惯性瞬间扫完整行。
    const fineScroll = event.deltaMode === WheelEvent.DOM_DELTA_PIXEL && Math.abs(delta) < 50;
    if (fineScroll && (Math.abs(wheelDistance) < 20 || (lastWheelStep && now - lastWheelStep < 75))) {
      return;
    }
    wheelDistance = 0;
    lastWheelStep = now;
    select(selected + Math.sign(delta));
    const target = items[selected];
    if (hoverId !== target.id) hidePreview();
    schedulePreview(target);
  }

  function schedulePreview(item: Item) {
    if (hoverTimer) clearTimeout(hoverTimer);
    if (hoverId === item.id) return;
    const delay = hoverId == null ? 105 : 45;
    hoverTimer = setTimeout(() => showPreview(item), delay);
  }

  function showPreview(item: Item) {
    if (!ready || items[selected]?.id !== item.id) return;
    hoverId = item.id;
    previewFailed = false;
    fullText = null;
    resetPreviewGesture();
    if (item.kind !== "image" && item.kind !== "files" && item.text == null) {
      const seq = showSeq;
      void invoke<string | null>("get_item_text", { itemId: item.id })
        .then((text) => {
          if (seq !== showSeq || hoverId !== item.id) return;
          fullText = text;
          previewFailed = text == null;
        })
        .catch(() => {
          if (seq === showSeq && hoverId === item.id) previewFailed = true;
        });
    }
  }

  function hidePreview() {
    if (hoverTimer) clearTimeout(hoverTimer);
    cancelLeave();
    hoverId = null;
    fullText = null;
    resetPreviewGesture();
  }

  function clearPointer() {
    if (pointedItemId == null) return;
    pointedItemId = null;
    wheelDistance = lastWheel = lastWheelStep = 0;
    reportSelection();
  }

  function onLeave() {
    clearPointer();
    hidePreview();
  }

  /** 离开方块/大块后延迟收起，留出鼠标移进大块的时间，避免中途闪一下消失。 */
  function scheduleLeave() {
    clearPointer();
    cancelLeave();
    if (hoverTimer) clearTimeout(hoverTimer);
    leaveTimer = setTimeout(onLeave, 240);
  }

  function cancelLeave() {
    if (leaveTimer) {
      clearTimeout(leaveTimer);
      leaveTimer = undefined;
    }
  }

  /**
   * 打开面板：先把骨架屏画出来并立刻显示窗口，数据回来后再换成真实条目。
   * 这样哪怕查库/缩略图慢，用户按下快捷键也能马上看到反馈，而不是干等。
   */
  async function handleShow(payload: PanelPosition) {
    const seq = ++showSeq;
    triggerId = isWindows ? payload?.triggerId ?? null : null;
    // 窗口已铺满整屏，舞台按后端算好的鼠标位置摆放
    workArea = payload?.workArea;
    stageX = payload?.stageX ?? 0;
    stageY = payload?.stageY ?? 0;
    shown = false;
    cancelSearch();
    loading = true;
    searching = composing = false;
    previewFailed = searchFailed = false;
    menu = null;
    removing = false;
    previewQueue = [];
    resultsQuery = query = "";
    onLeave();

    await tick();
    await nextPaint();
    if (seq !== showSeq) return;

    await invoke("reveal_panel");
    if (seq !== showSeq) return;
    shown = true;
    focusSearch();

    await load("");
  }

  function focusSearch() {
    if (focusTimer) clearTimeout(focusTimer);
    focusTimer = setTimeout(() => searchEl?.focus(), 60);
  }

  function relativeTime(ms: number) {
    const diff = Date.now() - ms;
    if (diff < 60_000) return "刚刚";
    if (diff < 3_600_000) return `${Math.floor(diff / 60_000)} 分钟前`;
    if (diff < 86_400_000) return `${Math.floor(diff / 3_600_000)} 小时前`;
    return `${Math.floor(diff / 86_400_000)} 天前`;
  }

  const matchPattern = $derived.by(() => {
    if (!resultsQuery || resultsQuery.length > 512) return null;
    const terms = resultsQuery.split(/\s+/).map((s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
    return new RegExp("(" + terms.join("|") + ")", "iu");
  });

  function highlight(text: string) {
    if (!matchPattern) return [text];
    if (text.length <= 1024) return text.split(matchPattern);
    // 长文预览只标第一处，避免重复词创建成千上万个节点。
    const match = matchPattern.exec(text);
    return match ? [text.slice(0, match.index), match[0], text.slice(match.index + match[0].length)] : [text];
  }

  $effect(() => {
    const el = pvTextEl;
    if (!el || !resultsQuery || (!fullText && !hovered?.text)) return;
    const mark = el.querySelector("mark");
    if (mark) el.scrollTop = Math.max(0, mark.offsetTop - el.clientHeight / 3);
  });

  /** UIScrollView 的橡皮筋系数，越小越硬 */
  const PV_RUBBER_C = 0.55;
  /** 滚轮输入静默后开始回弹 */
  const PV_RELEASE_GAP_MS = 45;
  /** 回弹弹簧：ω=30rad/s、ζ=0.7，带一点过冲（纯临界阻尼会显得僵硬） */
  const PV_SPRING_W = 30 / 1000;
  const PV_SPRING_K = PV_SPRING_W * PV_SPRING_W;
  const PV_SPRING_C = 2 * 0.7 * PV_SPRING_W;
  /** 拉出的累计量上限：容器高的这个比例 */
  const PV_RAW_RATIO = 0.3;
  /** 收尾阈值：位移与速度都足够小就停下 */
  const PV_SETTLE_PX = 0.3;
  const PV_SETTLE_VELOCITY = 0.01;

  /** Apple 的橡皮筋曲线：拉得越远越沉，渐近 dimension */
  function rubberBand(overscroll: number, dimension: number) {
    const distance = Math.abs(overscroll);
    const offset = (1 - 1 / ((distance * PV_RUBBER_C) / dimension + 1)) * dimension;
    return Math.sign(overscroll) * offset;
  }

  /** 由当前位移反推累计量，接着滚时位移不跳 */
  function inverseRubberBand(offset: number, dimension: number) {
    const distance = Math.min(Math.abs(offset), dimension - 1);
    const overscroll = (dimension / PV_RUBBER_C) * (1 / (1 - distance / dimension) - 1);
    return Math.sign(offset) * overscroll;
  }

  /** 清掉回弹状态 */
  function resetPreviewPull() {
    if (pvRaf) cancelAnimationFrame(pvRaf);
    pvRaf = 0;
    pvMode = "rest";
    pvOverscroll = 0;
    pvVelocity = 0;
    pvPull = 0;
  }

  /** 换条目 / 收面板：连手势状态一起重置 */
  function resetPreviewGesture() {
    resetPreviewPull();
    pvLastEdgeAt = 0;
  }

  function schedulePreviewFrame() {
    if (!pvRaf) pvRaf = requestAnimationFrame(stepPreviewSpring);
  }

  /** 松手：带着当前速度进入回弹弹簧 */
  function releasePreview(now: number) {
    pvMode = "spring";
    pvSpringLast = now;
    schedulePreviewFrame();
  }

  /** 每帧推进：拉出中盯着滚轮事件，回弹中积分弹簧 */
  function stepPreviewSpring(now: number) {
    pvRaf = 0;

    if (pvMode === "drag") {
      if (now - pvLastEdgeAt > PV_RELEASE_GAP_MS) releasePreview(now);
      else schedulePreviewFrame();
      return;
    }
    if (pvMode !== "spring") return;

    const dt = Math.min(32, now - pvSpringLast);
    pvSpringLast = now;
    pvVelocity += (-PV_SPRING_K * pvPull - PV_SPRING_C * pvVelocity) * dt;
    const next = pvPull + pvVelocity * dt;
    if (Math.abs(next) < PV_SETTLE_PX && Math.abs(pvVelocity) < PV_SETTLE_VELOCITY) {
      resetPreviewPull();
      return;
    }
    pvPull = next;
    schedulePreviewFrame();
  }

  /** 文本预览的滚动：能滚就交给原生滚动，滚到头或内容填满时拉出回弹位移 */
  function onPreviewWheel(event: WheelEvent) {
    const el = pvTextEl;
    if (!el) return;
    if (isWindows && event.ctrlKey) {
      // 让预览正文滚动，避免整个 WebView 随 Ctrl+滚轮缩放。
      event.preventDefault();
      const delta = Math.abs(event.deltaY) >= Math.abs(event.deltaX) ? event.deltaY : event.deltaX;
      el.scrollTop += event.deltaMode === WheelEvent.DOM_DELTA_LINE ? delta * 16 : delta;
      return;
    }
    if (event.ctrlKey || reducedMotion) return;
    const delta =
      event.deltaMode === WheelEvent.DOM_DELTA_LINE ? event.deltaY * 16 : event.deltaY;
    if (delta === 0 || Math.abs(event.deltaX) > Math.abs(event.deltaY)) return;

    const now = performance.now();
    const interval = Math.max(now - pvLastEdgeAt, 8);

    const overflow = el.scrollHeight - el.clientHeight;
    const atTop = el.scrollTop <= 0;
    const atBottom = Math.ceil(el.scrollTop) >= overflow;
    const atEdge =
      overflow <= 1 || (atTop && delta < 0) || (atBottom && delta > 0);
    if (!atEdge) {
      // 内容还能滚：交回原生滚动，正在拉的那一下先松掉
      if (pvMode === "drag") releasePreview(now);
      return;
    }

    event.preventDefault();

    pvLastEdgeAt = now;

    const dimension = el.clientHeight;
    const raw =
      (pvMode === "drag"
        ? pvOverscroll
        : inverseRubberBand(pvPull, dimension)) - delta;
    // 累计量上限：避免连续下滑把文字整块拉出预览
    const limit = dimension * PV_RAW_RATIO;
    pvOverscroll = Math.max(-limit, Math.min(limit, raw));
    pvMode = "drag";
    const target = rubberBand(pvOverscroll, dimension);
    const previous = pvPull;
    pvPull = target;
    pvVelocity = (target - previous) / interval;
    schedulePreviewFrame();
  }

  function resetPanel() {
    ++showSeq;
    triggerId = null;
    cancelSearch();
    shown = loading = searching = composing = false;
    menu = null;
    removing = false;
    previewQueue = [];
    searchEl?.blur();
    resultsQuery = query = "";
    if (focusTimer) clearTimeout(focusTimer);
    onLeave();
    items = [];
    thumbs = {};
    thumbMiss = {};
    fileIcons = {};
    fileImages = {};
  }

  onMount(() => {
    isWindows = navigator.platform.startsWith("Win");
    const saved = localStorage.getItem(themeKey);
    if (saved === "light" || saved === "dark") preferredTheme = saved;
    const appearance = matchMedia("(prefers-color-scheme: dark)");
    const motion = matchMedia("(prefers-reduced-motion: reduce)");
    const plain = matchMedia(
      "(prefers-reduced-transparency: reduce), (forced-colors: active), (prefers-contrast: more)",
    );
    function update() {
      systemDark = appearance.matches;
      reducedMotion = motion.matches;
      reducedTransparency = plain.matches;
      if (reducedMotion) resetPreviewGesture();
    }
    update();
    appearance.addEventListener("change", update);
    motion.addEventListener("change", update);
    plain.addEventListener("change", update);
    return () => {
      appearance.removeEventListener("change", update);
      motion.removeEventListener("change", update);
      plain.removeEventListener("change", update);
    };
  });

  onMount(async () => {
    noiseTex = makeNoiseTexture();
    unlisteners.push(
      await listen<PanelPosition>(
        "clip://show-panel",
        (event) => handleShow(event.payload),
      ),
    );
    unlisteners.push(
      await listen("clip://hide-panel", resetPanel),
      await listen("clip://confirm-paste", resetPanel),
    );
    unlisteners.push(
      await listen("clip://items-updated", () => {
        if (shown && !debounceTimer && !confirmAfterSearch) void load(query, items[selected]?.id);
      }),
    );
    unlisteners.push(
      await listen<FileProgress & { path: string }>(
        "clip://file-progress",
        (event) => {
          const { path, loaded, total, phase } = event.payload;
          if (phase === "done") {
            // 等缩略图真正挂上再收进度条，避免闪回图标布局
            setTimeout(() => {
              delete fileProgress[path];
            }, 300);
            return;
          }
          fileProgress[path] = { loaded, total, phase };
        },
      ),
    );

    window.addEventListener("keydown", onKeydown);
    window.addEventListener("keyup", onKeyup);
    window.addEventListener("focus", focusSearch);
  });

  onDestroy(() => {
    unlisteners.forEach((unlisten) => unlisten());
    unlisteners = [];
    window.removeEventListener("keydown", onKeydown);
    window.removeEventListener("keyup", onKeyup);
    window.removeEventListener("focus", focusSearch);
    cancelSearch();
    if (focusTimer) clearTimeout(focusTimer);
    onLeave();
  });
</script>

<svelte:window bind:innerWidth={viewportWidth} bind:innerHeight={viewportHeight} />

{#snippet matched(text: string)}
  {#each highlight(text) as part, i (i)}{#if i % 2}<mark>{part}</mark>{:else}{part}{/if}{/each}
{/snippet}

<main class="panel" class:night class:liquid class:shown data-material={material}>
  <div
    class="stage"
    bind:this={stageEl}
    style:left={layout.x + "px"}
    style:top={layout.y + "px"}
    style:transform={`scale(${layout.scale})`}
    style:--tile={TILE + "px"}
    style:--gap={GAP + "px"}
    style:--bleed={BLEED + "px"}
    style:--tex={noiseTex ? `url("${noiseTex}")` : "none"}
  >
    <div class="history" inert={!!menu}>
      <header data-glass="24">
        <div class="toolbar glass">
          <div class="brand">
            <img src="/favicon.png" alt="" width="28" height="28" />
            <h1>Cliparo</h1>
          </div>
          <div class="search-wrap">
            <svg class="search-icon" viewBox="0 0 20 20" aria-hidden="true">
              <circle cx="8.5" cy="8.5" r="5.9" />
              <path d="m13 13 4.4 4.4" />
            </svg>
            <input
              bind:this={searchEl}
              bind:value={query}
              oninput={onSearchInput}
              oncompositionstart={() => { composing = true; onSearchInput(); }}
              oncompositionend={() => { composing = false; onSearchInput(); }}
              class="search"
              role="combobox"
              aria-label="搜索剪贴板历史"
              aria-controls="history"
              aria-expanded="true"
              aria-activedescendant={ready && items[selected] ? `clip-${items[selected].id}` : undefined}
              placeholder="搜索剪贴板历史"
              spellcheck="false"
              autocomplete="off"
            />
            {#if query}
              <button class="search-clear" title="清空搜索" aria-label="清空搜索" onclick={clearQuery}>
                <svg viewBox="0 0 16 16" aria-hidden="true">
                  <path d="M4.5 4.5l7 7M11.5 4.5l-7 7" />
                </svg>
              </button>
            {/if}
          </div>
          <span class="count" class:filtered={!!query} aria-live="polite">
            {loading ? "载入中" : searching ? "搜索中" : searchFailed ? "读取失败" : `${items.length}${hasMore ? "+" : ""} 条`}
          </span>
          <UpdateButton {night} />
          <ThemeSwitch {night} toggle={toggleTheme} />
          <button class="escape" aria-label="关闭面板" title="关闭面板 (Esc)" onclick={closePanel}>Esc</button>
        </div>
      </header>

      <div
        class="grid"
        id="history"
        role="listbox"
        aria-label="剪贴板历史"
        aria-busy={loading || searching}
        inert={searching}
        use:liquidCards={{
          ids: items.map(item => item.id),
          index: selected,
          enabled: liquid && ready && !reducedMotion,
          sync: syncLenses,
        }}
      >
        {#if liquid}
          <svg width="0" height="0" class="optics" aria-hidden="true">
            <defs>
              <radialGradient id="reflection" gradientUnits="userSpaceOnUse">
                <stop stop-color="white" />
                <stop offset=".43" stop-color="#f4fcff" stop-opacity=".75" />
                <stop offset="1" stop-color="#c6e6ff" stop-opacity="0" />
              </radialGradient>
              <linearGradient id="lip-depth" x2="43%" y2="100%">
                <stop stop-color="var(--ring)" stop-opacity=".15" />
                <stop offset=".18" stop-color="var(--ring)" stop-opacity=".93" />
                <stop offset=".46" stop-color="var(--ring)" stop-opacity=".29" />
                <stop offset=".72" stop-color="var(--ring)" stop-opacity=".96" />
                <stop offset=".97" stop-color="var(--ring)" stop-opacity=".15" />
              </linearGradient>
              <linearGradient id="lip-light" x2="88%" y2="100%">
                <stop stop-color="white" stop-opacity=".48" />
                <stop offset=".09" stop-color="white" />
                <stop offset=".145" stop-color="#f5fcff" stop-opacity=".72" />
                <stop offset=".24" stop-color="#d7edff" stop-opacity=".12" />
                <stop offset=".43" stop-color="#deefff" stop-opacity="0" />
                <stop offset=".63" stop-color="#c0ddff" stop-opacity=".05" />
                <stop offset=".77" stop-color="#c0deff" stop-opacity=".18" />
                <stop offset=".87" stop-color="#edfaff" stop-opacity=".78" />
                <stop offset=".91" stop-color="white" />
                <stop offset="1" stop-color="#e4f3ff" stop-opacity=".1" />
              </linearGradient>
            </defs>
          </svg>
        {/if}
        {#if loading}
          {#each Array.from({ length: MAX_ITEMS }) as _, index (index)}
            <div class="slot" data-glass={liquid ? 25 : 22} aria-hidden="true">
              <div class="tile glass skeleton" style:--d={index}></div>
            </div>
          {/each}
        {:else}
          {#each items as item, index (item.id)}
            <div
              class="slot"
              class:selected={index === selected}
              class:pointed={pointedItemId === item.id && index === selected}
              data-glass={liquid ? 25 : 22}
              role="option"
              id={`clip-${item.id}`}
              aria-label={item.kind === "files" ? fileName(item) : item.preview || item.text || ""}
              aria-selected={index === selected}
              tabindex="-1"
              onpointerdown={(event) => { if (event.button === 2) void openMenu(event, item); }}
              oncontextmenu={(event) => openMenu(event, item)}
              onclick={() => paste(item)}
              onkeydown={(event) => onTileKeydown(event, item)}
              onpointermove={(event) => onTileMove(event, item, index)}
              onwheel={(event) => onTileWheel(event, item, index)}
              onmouseleave={scheduleLeave}
            >
              <div class="tile glass" class:media={item.kind === "image" || hasImagePreview(item)} style:--d={index}>
                <div class="face">
                  <div class="tile-body">
                    {#if item.kind === "image"}
                      {#if thumbs[item.id]}
                        <img class="tile-img" src={thumbs[item.id]} alt="" />
                      {:else if thumbMiss[item.id]}
                        <span class="tile-img placeholder">图片</span>
                      {:else}
                        <span class="tile-img sk-img" aria-hidden="true"></span>
                      {/if}
                    {:else if hasImagePreview(item)}
                      <img class="tile-img" src={fileImages[filePath(item)]} alt="" />
                    {:else if item.kind === "files"}
                      <div class="file-tile">
                        <div class="file-icon">
                          {#if fileIcons[filePath(item)]}
                            <img src={fileIcons[filePath(item)]} alt="" />
                          {:else}
                            <span class="file-ext">{fileExt(item) || "FILE"}</span>
                          {/if}
                        </div>
                        <span class="file-name">{@render matched(fileName(item))}</span>
                        {#if progressOf(item) || fileCount(item) > 1}
                          <span class="file-type">{fileMetaText(item)}</span>
                        {/if}
                      </div>
                    {:else}
                      <span class="tile-text" dir="auto">{@render matched(item.preview || item.text || "")}</span>
                    {/if}
                  </div>

                  {#if progressOf(item)}
                    <span class="file-progress" class:indeterminate={progressOf(item)?.phase === "decode"}>
                      <span class="fp-fill" style={progressStyle(item)}></span>
                    </span>
                  {/if}

                  <div class="tile-caption">
                    <kbd aria-hidden="true">{(index + 1) % 10}</kbd>
                    <span class="cap-time">{relativeTime(item.createdAt)}</span>
                    <button
                      class="pin"
                      class:pinned={item.pinned}
                      aria-pressed={item.pinned}
                      aria-label={item.pinned ? "取消固定" : "固定"}
                      title={item.pinned ? "取消固定" : "固定"}
                      onclick={(event) => togglePin(item, event)}
                    >
                      <svg viewBox="0 0 20 20" aria-hidden="true">
                        <path d="m10.8 2.1 7.1 7.1-2 1.5-1.3-.4-4.1 4.1.1 2-1.2 1.2-7-7 1.2-1.2 2 .1 4.1-4.1-.4-1.3zM5.9 14.1l-3.7 3.7" />
                      </svg>
                    </button>
                  </div>
                </div>
                {#if liquid}
                  <svg class="prism" viewBox={`${BLEED} ${BLEED} ${TILE} ${TILE}`} aria-hidden="true" fill="none">
                    <defs>
                      <path id={`lip-${item.id}`} d={REST} />
                      <radialGradient class="pointer-light" id={`light-${item.id}`} href="#reflection" r="54" />
                      <radialGradient class="pull-light" id={`pull-${item.id}`} href="#reflection" r="28" />
                    </defs>
                    <use class="caustic" href={`#lip-${item.id}`} />
                    <use class="lip" href={`#lip-${item.id}`} />
                    <use class="glint" href={`#lip-${item.id}`} />
                    <use class="shine" href={`#lip-${item.id}`} stroke={`url(#light-${item.id})`} />
                    <use class="flare" href={`#lip-${item.id}`} stroke={`url(#pull-${item.id})`} />
                  </svg>
                {/if}
              </div>
            </div>
          {:else}
            <div class="empty" data-glass="22">
              <div class="glass empty-body" role="status">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  {#if query}
                    <circle cx="10" cy="10" r="7" />
                    <path d="m15 15 6 6M7 10h6" />
                  {:else}
                    <rect x="8" y="2" width="8" height="4" rx="2" />
                    <path d="M8 4H6a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2h-2M9 12h6M9 16h4" />
                  {/if}
                </svg>
                {searchFailed ? "历史读取失败，请重新打开面板" : query ? "没有匹配的记录" : "复制的内容会显示在这里"}
              </div>
            </div>
          {/each}
          {#if items.length && !liquid}
            <div
              class="selection"
              aria-hidden="true"
              style:transform={`translate3d(${(selected % COLS) * (TILE + GAP)}px, ${Math.floor(selected / COLS) * (TILE + GAP)}px, 0)`}
            >
              {#key selected}<span></span>{/key}
            </div>
          {/if}
        {/if}
      </div>
    </div>

    {#if hovered}
      {#key hovered.id}
        <div
          class="preview-slot"
          data-glass="24"
          style:left={card.left + "px"}
          style:top={card.top + "px"}
          style:width={layout.preview + "px"}
          style:height={layout.preview + "px"}
          style:--ox={card.origin + "px"}
          style:--oy={hoverIndex < COLS ? "100%" : "0%"}
          aria-hidden="true"
          onmouseenter={cancelLeave}
          onmouseleave={scheduleLeave}
        >
          <div class="preview glass">
            {#if hovered.kind === "image" || hasImagePreview(hovered)}
              <div class="pv-media">
                {#if bigImage}
                  <img src={bigImage} alt="" />
                {:else if thumbMiss[hovered.id]}
                  <span class="preview-loading">无法预览</span>
                {:else}
                  <span class="sk-fill" aria-hidden="true"></span>
                  <span class="preview-loading">载入中…</span>
                {/if}
              </div>
            {:else if hovered.kind === "files"}
              <div class="preview-file">
                <div class="pv-file-icon">
                  {#if fileIcons[filePath(hovered)]}
                    <img src={fileIcons[filePath(hovered)]} alt="" />
                  {:else}
                    <span class="file-ext">{fileExt(hovered) || "FILE"}</span>
                  {/if}
                </div>
                <span class="pv-file-name">{@render matched(fileName(hovered))}</span>
                <span class="pv-file-type">{fileMetaText(hovered)}</span>
                <span class="pv-file-path">{@render matched(filePath(hovered))}</span>
              </div>
              {#if progressOf(hovered)}
                <span
                  class="file-progress"
                  class:indeterminate={progressOf(hovered)?.phase === "decode"}
                >
                  <span class="fp-fill" style={progressStyle(hovered)}></span>
                </span>
              {/if}
            {:else}
              <div
                class="preview-text"
                bind:this={pvTextEl}
                onwheel={onPreviewWheel}
                style={pvPull
                  ? `transform:translate3d(0,${pvPull.toFixed(2)}px,0)`
                  : undefined}
              >{#if previewFailed}无法读取全文{:else}{@render matched(fullText ?? hovered.text ?? hovered.preview)}{/if}</div>
            {/if}
          </div>
        </div>
      {/key}
    {/if}

  </div>
  {#if menu}
    <button oncontextmenu={(event) => event.preventDefault()} class="menu-backdrop" aria-label="关闭卡片菜单" tabindex="-1" disabled={removing} onclick={dismissMenu}></button>
    <div class="card-menu" style:left={menu.x + "px"} style:top={menu.y + "px"}>
      <button oncontextmenu={(event) => event.preventDefault()} bind:this={removeButton} disabled={removing} onclick={removeItem}>从历史移除</button>
      {#if removeError}<span role="alert">移除失败，请重试</span>{/if}
    </div>
  {/if}
</main>

<style>
  .panel {
    color-scheme: light;
    --ink: #122628;
    --secondary: #243d40;
    --accent: #005c50;
    --ring: #007f6c;
    --solid: #f5fafb;
    --body: rgb(248 253 255 / 78%);
    --blur: rgb(249 253 255 / 76%);
    --highlight: rgb(255 255 255 / 52%);
    --edge: rgb(255 255 255 / 98%);
    --bevel: rgb(255 255 255 / 30%);
    --shade: rgb(7 43 53 / 18%);
    --well: rgb(23 59 62 / 10%);
    --selection: rgb(123 244 211 / 38%);
    --shadow: 0 2px 5px rgb(0 20 28 / 13%), 0 9px 22px rgb(4 21 32 / 15%);
    position: fixed;
    inset: 0;
    overflow: hidden;
    color: var(--ink);
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI Variable Text", "Segoe UI",
      "PingFang SC", "Microsoft YaHei UI", sans-serif;
    font-variant-numeric: tabular-nums;
    -webkit-user-select: none;
    user-select: none;
  }

  .panel:where(.night) {
    color-scheme: dark;
    --ink: #f7fcff;
    --secondary: #e0ebed;
    --accent: #91ffe0;
    --ring: #76f8d0;
    --solid: #182429;
    --body: rgb(12 23 30 / 80%);
    --blur: rgb(12 22 28 / 76%);
    --highlight: rgb(237 255 255 / 16%);
    --edge: rgb(255 255 255 / 68%);
    --bevel: rgb(225 250 255 / 13%);
    --shade: rgb(3 9 16 / 30%);
    --well: rgb(230 251 255 / 13%);
    --selection: rgb(39 194 159 / 22%);
    --shadow: 0 2px 5px rgb(0 5 10 / 23%), 0 11px 26px rgb(0 6 14 / 26%);
  }

  .stage {
    position: absolute;
    width: 592px;
    height: 642px;
    transform-origin: top left;
    pointer-events: none;
  }

  .history {
    position: absolute;
    inset: 152px 16px auto;
    display: grid;
    gap: 12px;
    pointer-events: auto;
  }

  .glass {
    position: relative;
    isolation: isolate;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    overflow: hidden;
    border-radius: 22px;
    background:
      linear-gradient(145deg, var(--bevel), transparent 46%, rgb(199 243 255 / 7%) 90%),
      var(--body);
    box-shadow:
      inset 0 1px 1px var(--bevel),
      inset 0 -2px 5px var(--shade),
      inset 0 0 0 1px var(--bevel),
      0 0 0 .5px var(--shade),
      var(--shadow);
    -webkit-backdrop-filter: saturate(155%) blur(18px);
    backdrop-filter: saturate(155%) blur(18px);
  }

  /* 原生材质已经处理了桌面背景，只叠加轻薄的明暗层。 */
  .panel[data-material="blur"] .glass {
    background-color: var(--blur);
  }

  .panel:not([data-material="plain"]) .glass {
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }

  .glass::before,
  .glass::after {
    content: "";
    position: absolute;
    inset: 0;
    pointer-events: none;
    border-radius: inherit;
  }

  .glass::before {
    background: radial-gradient(95px 76px at var(--light-x, 30%) var(--light-y, 8%), var(--highlight), transparent);
    opacity: 0;
    transition: opacity 180ms ease-out;
  }

  .pointed .tile::before {
    opacity: 0.85;
  }

  /* 窄边缘在两个对角处反光，图像内容之上也保留同一轮廓。 */
  .glass::after {
    z-index: 2;
    padding: 1.2px;
    background:
      radial-gradient(56px 44px at var(--light-x, 12%) var(--light-y, 4%), var(--edge), transparent),
      linear-gradient(142deg, var(--edge) 5%, var(--bevel) 32%, transparent 52%, var(--edge) 100%);
    -webkit-mask: linear-gradient(#000 0 0) content-box, linear-gradient(#000 0 0);
    mask: linear-gradient(#000 0 0) content-box, linear-gradient(#000 0 0);
    -webkit-mask-composite: xor;
    mask-composite: exclude;
  }

  button {
    display: grid;
    place-items: center;
    flex: none;
    padding: 0;
    border: 0;
    font: inherit;
    color: inherit;
    background: transparent;
    cursor: pointer;
    transition: transform 260ms cubic-bezier(.2, 1.65, .35, 1), background 120ms;
  }

  button:hover {
    background: var(--well);
  }

  button:active {
    transform: scale(.87);
    transition-duration: 65ms;
  }

  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  svg {
    fill: none;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-width: 1.65;
  }

  header {
    height: 48px;
  }

  .toolbar {
    display: flex;
    align-items: center;
    gap: 12px;
    border-radius: 24px;
    padding: 0 12px;
    font-size: 14px;
  }

  .toolbar > * {
    position: relative;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .toolbar:has(:global(.update)) .brand {
    display: none;
  }

  .brand::after {
    content: "";
    width: 1px;
    height: 18px;
    margin-left: 6px;
    background: currentColor;
    opacity: .2;
  }

  h1 {
    margin: 0;
    font-size: 15px;
    line-height: 1;
    font-weight: 650;
    letter-spacing: -.025em;
  }

  .search-wrap {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .search-icon {
    width: 17px;
    height: 17px;
    flex: none;
    color: var(--secondary);
  }

  .search-wrap:focus-within .search-icon {
    color: var(--accent);
    stroke-width: 2;
  }

  .search {
    flex: 1;
    min-width: 0;
    height: 38px;
    padding: 0;
    border: 0;
    outline: none;
    background: transparent;
    font: inherit;
    color: var(--ink);
    caret-color: var(--accent);
    -webkit-user-select: text;
    user-select: text;
  }

  .search::placeholder {
    color: var(--secondary);
    opacity: 1;
  }

  .search-clear {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--well);
  }

  .search-clear svg {
    width: 14px;
    height: 14px;
  }

  .count,
  .escape {
    color: var(--secondary);
    font-size: 12px;
    font-weight: 500;
  }

  .count.filtered {
    min-width: 40px;
    text-align: right;
    white-space: nowrap;
  }

  mark {
    border-radius: 3px;
    background: #a9eddb;
    color: #08382f;
    text-shadow: none;
    box-decoration-break: clone;
    -webkit-box-decoration-break: clone;
  }

  .night mark {
    background: #256458;
    color: #e1fff6;
  }

  @media (forced-colors: active) {
    mark, .night mark {
      background: Highlight;
      color: HighlightText;
      text-decoration: underline;
    }
  }

  .escape {
    width: 38px;
    height: 26px;
    border-radius: 10px;
    background: var(--well);
    box-shadow: inset 0 0 0 .5px var(--shade), 0 1px 0 var(--bevel);
  }

  .escape:hover {
    background: var(--selection);
  }

  .grid {
    position: relative;
    display: grid;
    grid-template-columns: repeat(5, var(--tile));
    grid-template-rows: repeat(2, var(--tile));
    gap: var(--gap);
  }

  .slot {
    position: relative;
    min-width: 0;
    border-radius: 22px;
    cursor: pointer;
  }

  .slot.selected {
    z-index: 1;
  }

  .tile {
    transition: transform 260ms cubic-bezier(.16, 1.55, .34, 1), background-color 140ms;
  }

  .selected .tile {
    background-image:
      linear-gradient(var(--selection), var(--selection)),
      linear-gradient(145deg, var(--bevel), transparent 55%);
  }

  .selected .tile-body {
    animation: lift 290ms ease-out;
  }

  .pointed .tile {
    transform: translateY(-1px) scale(1.025);
  }

  .slot:active .tile {
    transform: scale(.955);
    transition: transform 65ms ease-out;
  }

  .selection {
    position: absolute;
    z-index: 2;
    top: 0;
    left: 0;
    width: var(--tile);
    height: var(--tile);
    pointer-events: none;
    transition: transform 220ms cubic-bezier(.21, .94, .32, 1.085);
  }

  @supports (animation-timing-function: linear(0, 1)) {
    .selection {
      transition: transform 275ms linear(0, .13 6%, .46 15%, .8 26%, .96 35%, 1.024 47%, 1.01 61%, .997 77%, 1);
    }
  }

  .selection span {
    position: absolute;
    inset: -1.5px;
    border-radius: 23.5px;
    box-shadow: 0 0 0 2px var(--ring), inset 0 0 0 1px rgb(255 255 255 / 76%), 0 3px 10px var(--shade);
    animation: rebound 325ms ease-in-out;
  }

  .shown .toolbar,
  .shown .tile {
    animation: arrive 360ms ease-out;
  }

  .shown .tile {
    animation-delay: calc(var(--d) * 7ms);
    animation-fill-mode: backwards;
  }

  @keyframes arrive {
    0% { opacity: .75; scale: .97 .93; }
    40% { opacity: 1; scale: 1.014 1.046; }
    68% { scale: .993 .985; }
    84% { scale: 1.002 1.004; }
    100% { scale: 1; }
  }

  @keyframes lift {
    0% { transform: scale(.96); }
    45% { transform: scale(1.008); }
    72% { transform: scale(.993); }
    100% { transform: none; }
  }

  @keyframes rebound {
    0% { transform: scale(.95, 1.02); }
    42% { transform: scale(1.045, .975); }
    68% { transform: scale(.986, 1.018); }
    100% { transform: none; }
  }

  .tile-body {
    position: absolute;
    inset: 11px 11px 31px;
    overflow: hidden;
  }

  .tile-text {
    display: -webkit-box;
    font-size: 13px;
    font-weight: 480;
    line-height: 19px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
  }

  .media .tile-body {
    inset: 0;
  }

  .tile-img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .tile-img.placeholder {
    display: grid;
    place-items: center;
    font-size: 12px;
  }

  .file-tile {
    display: grid;
    justify-items: center;
    align-content: center;
    gap: 3px;
    height: 100%;
    grid-template-columns: minmax(0, 1fr);
  }

  .file-icon,
  .pv-file-icon {
    display: grid;
    place-items: center;
  }

  .file-icon img,
  .pv-file-icon img {
    width: 34px;
    height: 34px;
    object-fit: contain;
    filter: drop-shadow(0 2px 3px rgb(0 20 28 / 16%));
  }

  .file-tile:has(.file-type) .file-icon > * {
    width: 26px;
    height: 26px;
  }

  .file-ext {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    box-sizing: border-box;
    overflow: hidden;
    background: var(--well);
    border-radius: 9px;
    color: var(--accent);
    font-size: 10px;
    font-weight: 650;
    line-height: 1.1;
    word-break: break-all;
  }

  .file-name,
  .file-type {
    max-width: 100%;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: 11.5px;
    font-weight: 550;
    line-height: 15px;
  }

  .file-type {
    color: var(--secondary);
    font-size: 10px;
    line-height: 12px;
  }

  .tile-caption {
    position: absolute;
    inset: auto 0 0;
    padding: 0 10px 9px;
    height: 19px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: var(--secondary);
    font-size: 10.5px;
    font-weight: 500;
    white-space: nowrap;
  }

  .media {
    --caption-shade: linear-gradient(transparent, rgb(1 12 18 / 72%) 52%, rgb(1 12 18 / 78%));
  }

  .media .tile-caption {
    padding-top: 18px;
    background: var(--caption-shade);
    color: #fff;
  }

  kbd {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    background: var(--well);
    border-radius: 6px;
    font: 600 11px/1 system-ui, sans-serif;
  }

  .media kbd {
    background: rgb(255 255 255 / 22%);
  }

  .selected kbd {
    background: var(--accent);
    color: var(--solid);
  }

  .cap-time {
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 63px;
  }

  .pin {
    position: absolute;
    right: 7px;
    bottom: 5px;
    width: 27px;
    height: 27px;
    border-radius: 50%;
    opacity: 0;
    pointer-events: none;
    transform: scale(.82);
  }

  .pin svg {
    width: 15px;
    height: 15px;
  }

  .pin.pinned,
  .pointed .pin,
  .pin:focus-visible {
    pointer-events: auto;
    opacity: 1;
    transform: none;
    color: var(--accent);
  }

  .pin.pinned svg {
    fill: currentColor;
  }

  .media .pin {
    color: #fff;
  }

  .tile-caption:has(.pinned) .cap-time,
  .pointed .cap-time,
  .slot:has(.pin:focus-visible) .cap-time {
    visibility: hidden;
  }

  .slot .pin:active {
    transform: scale(.8);
  }

  .empty {
    grid-area: 1 / 1 / 2 / -1;
    width: 280px;
    height: 80px;
    justify-self: center;
  }

  .empty-body {
    display: flex;
    justify-content: center;
    align-items: center;
    gap: 12px;
    color: var(--secondary);
    font-size: 14px;
  }

  .empty svg {
    color: var(--accent);
    width: 24px;
    height: 24px;
  }

  .preview-slot {
    position: absolute;
    pointer-events: auto;
    container-type: inline-size;
  }

  .preview {
    border-radius: 24px;
    transform-origin: var(--ox) var(--oy);
    animation: unfold 320ms ease-out;
  }

  @keyframes unfold {
    0% { transform: scale(.86, .78); opacity: .6; }
    42% { transform: scale(1.018, 1.038); opacity: 1; }
    68% { transform: scale(.992, .986); }
    100% { transform: none; }
  }

  .pv-media {
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
  }

  .pv-media img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  .preview-loading {
    font-size: 13px;
    color: var(--secondary);
  }

  .preview-text {
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    padding: 15px;
    overflow-y: auto;
    overscroll-behavior: contain;
    color: var(--ink);
    font-size: 14px;
    line-height: 1.55;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    scrollbar-width: thin;
  }

  .preview-file {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 100%;
    padding: 12px;
    box-sizing: border-box;
    text-align: center;
  }

  .pv-file-icon img,
  .pv-file-icon .file-ext {
    width: 30cqw;
    height: 30cqw;
    font-size: 13px;
  }

  .pv-file-name,
  .pv-file-type,
  .pv-file-path {
    display: -webkit-box;
    max-width: 100%;
    overflow: hidden;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .pv-file-name {
    font-size: 13px;
    line-height: 17px;
    font-weight: 600;
  }

  .pv-file-type,
  .pv-file-path {
    font-size: 11px;
    line-height: 14px;
    color: var(--secondary);
  }

  .pv-file-type {
    color: var(--accent);
    font-weight: 550;
    -webkit-line-clamp: 1;
    line-clamp: 1;
  }

  @container (width < 168px) {
    .preview-file {
      padding: 9px;
      gap: 3px;
    }

    .pv-file-icon img,
    .pv-file-icon .file-ext {
      width: 30px;
      height: 30px;
    }

    .pv-file-name,
    .pv-file-path {
      -webkit-line-clamp: 1;
      line-clamp: 1;
    }
  }

  .menu-backdrop {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border: 0;
    background: transparent;
  }

  .card-menu {
    position: absolute;
    padding: 4px;
    color: var(--ink);
    background: var(--solid);
    border-radius: 10px;
    box-shadow: var(--shadow);
  }

  .card-menu button {
    padding: 8px 16px;
    border: 0;
    border-radius: 6px;
    color: inherit;
    background: transparent;
    font: inherit;
  }

  .card-menu button:is(:hover, :focus-visible) { background: var(--well); }
  .card-menu span { display: block; font-size: 12px; }

  .file-progress {
    overflow: hidden;
    background: var(--well);
    border-radius: 99px;
    position: absolute;
    left: 18%;
    bottom: 3px;
    width: 64%;
    height: 3px;
  }

  .fp-fill {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
    transition: width 120ms linear;
  }

  .indeterminate > span {
    width: 48%;
    animation: progress 1050ms ease-in-out infinite alternate;
  }

  @keyframes progress {
    to { transform: translateX(109%); }
  }

  .slot[aria-hidden] {
    cursor: default;
    pointer-events: none;
  }

  .skeleton,
  .sk-img,
  .sk-fill {
    background-image: var(--tex);
    background-size: 150%;
    background-position: calc(12% + var(--d, 0) * 8%) 20%;
    background-blend-mode: soft-light;
  }

  .sk-img,
  .sk-fill {
    position: absolute;
    inset: 0;
  }

  .skeleton::before,
  .sk-img::before,
  .sk-fill::before {
    content: "";
    position: absolute;
    inset: 0;
    opacity: .65;
    background: linear-gradient(108deg, transparent 15%, var(--highlight), transparent 80%);
    transform: translateX(-120%);
    animation: sweep 1.35s ease-in-out infinite;
    animation-delay: calc(var(--d, 0) * 60ms);
  }

  @keyframes sweep {
    to { transform: translateX(120%); }
  }

  /* 两端共用灰底和棱边，原生材质只负责卡片下方的桌面。 */
  .liquid {
    --tint: rgb(21 25 34 / 72%);
    --ink: white;
    --secondary: #f2f5fc;
    --accent: white;
    --well: rgb(0 0 0 / 14%);
    --highlight: rgb(210 224 255 / 7%);
    --rim: rgb(228 238 255 / 25%);
    --ring: #f2f7ff;
    --badge-ink: #182334;
    --selection: transparent;
    --flow: linear(0, .12 5%, .41 12%, .8 21%, 1.04 29%, 1.105 37%, 1.06 47%, .99 60%, .982 69%, 1.003 87%, 1);
    text-shadow: 0 1px 1px rgb(0 8 20 / 26%);
  }

  .liquid:not(.night) {
    --tint: rgb(242 245 248 / 68%);
    --ink: #172428;
    --secondary: #243136;
    --accent: #162f34;
    --well: rgb(255 255 255 / 28%);
    --highlight: rgb(255 255 255 / 21%);
    --rim: rgb(20 33 49 / 21%);
    --ring: #203a59;
    --badge-ink: white;
    text-shadow: none;
  }

  /* Windows 关闭系统透明效果时仍保留卡片轮廓和动效。 */
  .liquid[data-material="plain"] {
    --tint: #151922;
  }

  .liquid:not(.night)[data-material="plain"] {
    --tint: #f2f5f8;
  }

  .panel.liquid .glass {
    background: var(--tint);
    box-shadow: 0 0 0 .75px var(--rim), 0 2px 5px rgb(7 17 35 / 11%);
  }

  .liquid .glass::after {
    padding: 1px;
    background:
      radial-gradient(48px at var(--light-x, 15%) var(--light-y, 0%), #fffffff0, transparent),
      linear-gradient(137deg, #fff4, transparent 36%, transparent 72%, #fff3);
  }

  /* 阴影在玻璃外侧，保持半透明灰底的亮度。 */
  .liquid .slot::before {
    content: "";
    position: absolute;
    inset: var(--lens, 0);
    border-radius: var(--radius, 25px);
    box-shadow:
      0 1.5px 3px rgb(9 22 44 / 12%),
      0 4px 9px -3px rgb(11 26 52 / 9%);
    pointer-events: none;
  }

  .panel.liquid .tile {
    box-shadow: none;
    pointer-events: none;
    transform: none;
  }

  .liquid .tile::before,
  .liquid .tile::after {
    display: none;
  }

  .face {
    position: absolute;
    inset: 0;
  }

  .liquid .slot:global([data-pulling]) .tile {
    position: absolute;
    inset: calc(-1 * var(--bleed));
    width: auto;
    height: auto;
    border-radius: 0;
    clip-path: var(--surface);
  }

  .liquid .slot:global([data-pulling]) .face,
  .liquid .slot:global([data-pulling]) .prism {
    inset: var(--bleed);
  }

  .liquid .face {
    transform: var(--drift, none);
  }

  .liquid .media .tile-body {
    transform: var(--stretch, none);
  }

  /* 图片和遮光渐变一起延伸，角标仍跟随卡身。 */
  .liquid .media .tile-caption {
    background: none;
  }

  .liquid .media .tile-body::after {
    content: "";
    position: absolute;
    inset: auto 0 0;
    height: 46px;
    background: var(--caption-shade);
  }

  .optics {
    position: absolute;
    pointer-events: none;
  }

  .prism {
    position: absolute;
    inset: 0;
    width: var(--tile);
    height: var(--tile);
    overflow: visible;
    pointer-events: none;
    stroke-linejoin: round;
  }

  /* 卡面裁切掉笔画外侧的一半，用窄明暗面和偏心聚光表现玻璃厚度。 */
  .prism .lip {
    stroke: url(#lip-depth);
    stroke-width: 1.15px;
    stroke-opacity: .37;
    transition: stroke-opacity 140ms ease-out, stroke-width 140ms ease-out;
  }

  .selected .lip {
    stroke-width: 1.85px;
    stroke-opacity: 1;
  }

  .prism .caustic {
    stroke: url(#lip-light);
    stroke-width: 5.4px;
    stroke-opacity: .41;
  }

  .prism .glint {
    stroke: url(#lip-light);
    stroke-width: 1.45px;
  }

  .prism .shine {
    stroke-width: 2.2px;
    opacity: 0;
    transition: opacity 160ms ease-out;
  }

  .pointed .shine {
    opacity: .88;
  }

  .prism .flare {
    stroke-width: 2.5px;
    opacity: var(--tension, 0);
  }

  .liquid .toolbar {
    padding-inline: 14px 11px;
    gap: 10px;
  }

  .liquid .brand,
  .liquid .count:not(.filtered) {
    display: none;
  }

  .liquid .search-wrap {
    gap: 10px;
  }

  .liquid .search-icon {
    width: 19px;
    height: 19px;
  }

  .liquid .search,
  .liquid .escape {
    text-shadow: inherit;
    font-weight: 450;
  }

  .liquid .escape {
    border-radius: 14px;
    background: var(--well);
    box-shadow: inset 0 0 0 .75px var(--rim);
  }

  .liquid .slot,
  .liquid .tile {
    border-radius: 25px;
  }

  .liquid .tile-body {
    animation: none;
  }

  .liquid .tile-text {
    font-weight: 500;
    line-height: 18px;
  }

  .liquid kbd {
    background: transparent;
    color: inherit;
    font-weight: 500;
    text-shadow: inherit;
  }

  .liquid .preview-text,
  .liquid .preview-file {
    background: var(--well);
  }

  .liquid .selected kbd {
    color: var(--badge-ink);
    background: var(--ring);
    box-shadow: 0 1px 4px #00172938;
    border-radius: 50%;
    text-shadow: none;
  }

  .liquid .cap-time {
    opacity: 0;
  }

  .liquid .pointed .cap-time {
    visibility: visible;
    opacity: 1;
    margin-right: 21px;
    font-size: 10px;
  }

  .liquid .pin {
    filter: drop-shadow(0 1px 2px #0006);
  }

  .liquid .slot:active .tile {
    transform: scale(.985);
    transition-duration: 90ms;
  }

  .liquid.shown .tile,
  .liquid.shown .toolbar {
    animation: surface 560ms var(--flow) backwards;
  }

  .liquid.shown .tile {
    animation-delay: calc(var(--d) * 9ms);
  }

  .liquid .preview {
    animation: float-out 540ms var(--flow);
  }

  @keyframes surface {
    from { opacity: .45; scale: .96 .83; translate: 0 7px; }
    to { opacity: 1; scale: 1; translate: 0 0; }
  }

  @keyframes float-out {
    from { opacity: .3; transform: scale(.78, .66); }
    to { opacity: 1; transform: scale(1); }
  }

  @media (prefers-reduced-motion: reduce) {
    .panel *,
    .panel *::before,
    .panel *::after {
      animation: none !important;
      transition: none !important;
    }

    .panel .pointed .tile,
    .panel .slot:active .tile,
    .panel button:active {
      transform: none;
    }

    .indeterminate > span {
      width: 100%;
      opacity: .65;
    }
  }

  @media (prefers-reduced-transparency: reduce), (prefers-contrast: more), (forced-colors: active) {
    .panel[data-material] .glass {
      background: var(--solid);
      -webkit-backdrop-filter: none;
      backdrop-filter: none;
      outline: 1px solid var(--secondary);
    }

    .glass::before,
    .glass::after {
      display: none;
    }

    .panel .selected .tile {
      outline: 3px solid var(--accent);
    }

    .selection {
      display: none;
    }
  }
</style>
