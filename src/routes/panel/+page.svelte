<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";

  type Item = {
    id: number;
    kind: string;
    text: string;
    preview: string;
    sourceApp: string | null;
    sourceBundle: string | null;
    createdAt: number;
    lastUsedAt: number | null;
    useCount: number;
    pinned: boolean;
  };

  /** 文件缩略图加载进度 */
  type FileProgress = {
    loaded: number;
    total: number;
    phase: "read" | "decode" | "done";
  };

  const COLS = 5;
  /** 面板最多显示 10 条 */
  const MAX_ITEMS = 10;
  /** 悬停预览正方形边长 */
  const PREVIEW = 200;

  let items = $state<Item[]>([]);
  let query = $state("");
  let selected = $state(0);
  let searchEl = $state<HTMLInputElement | undefined>();
  /** 内容舞台 */
  let stageEl = $state<HTMLElement | undefined>();
  /** 舞台在窗口内的逻辑偏移 */
  let stageX = $state(0);
  let stageY = $state(0);
  let tileEls: (HTMLElement | undefined)[] = [];
  /** 面板是否已显示 */
  let shown = $state(false);
  /** 首次拉取数据期间显示骨架屏 */
  let loading = $state(false);
  /** 生成式噪声贴图 */
  let noiseTex = $state("");
  /** 缩略图取不到的条目 */
  let thumbMiss = $state<Record<number, boolean>>({});
  /** 悬停大图取不到 */
  let previewFailed = $state(false);

  let hoverId = $state<number | null>(null);
  let cardStyle = $state("");
  let cardEdge = $state<"top" | "bottom">("top");
  let thumbs = $state<Record<number, string>>({});
  /** 文件图标，key 为文件路径 */
  let fileIcons = $state<Record<string, string>>({});
  /** 图片文件的内容缩略图，key 为文件路径 */
  let fileImages = $state<Record<string, string>>({});
  /** 图片文件加载进度，key 为文件路径 */
  let fileProgress = $state<Record<string, FileProgress>>({});
  /** 正在加载中的图片文件缩略图：path -> Promise */
  const fileImageLoads = new Map<string, Promise<string | null>>();
  /** 排队 / 进行中的缩略图数量 */
  let pendingFileLoads = $state(0);
  /** 后端已收到松手但缩略图还没加载完 */
  let awaitingPaste = $state(false);
  let bigImage = $state<string | null>(null);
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

  /** 还没加载完的缩略图进度条目 */
  const activeProgress = $derived(
    Object.values(fileProgress).filter((progress) => progress.phase !== "done"),
  );
  /** 只有「松手后等大文件加载完再粘贴」时才锁面板、显示居中进度条 */
  const overlayOn = $derived(awaitingPaste);
  /** 遮罩里的总进度 */
  const overlayProgress = $derived.by(() => {
    let loaded = 0;
    let total = 0;
    let decoding = false;
    for (const progress of activeProgress) {
      total += progress.total || 0;
      if (progress.phase === "decode") {
        decoding = true;
        loaded += progress.total || 0;
      } else {
        loaded += progress.loaded || 0;
      }
    }
    const pct = total > 0 ? Math.min(100, Math.round((loaded / total) * 100)) : 0;
    // 还在排队 / 解码中时没有可量化的进度，用不定长流光，避免停在 0%
    const indeterminate = decoding || total === 0;
    return { pct, indeterminate, decoding };
  });
  /** 面板根节点样式：噪声贴图 + 舞台偏移 */
  const panelStyle = $derived(
    `${noiseTex ? `--tex:url("${noiseTex}");` : ""}--stage-x:${stageX}px;--stage-y:${stageY}px;`,
  );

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
    const seq = ++loadSeq;
    try {
      const next = await invoke<Item[]>("get_items", {
        query: q,
        limit: MAX_ITEMS,
      });
      if (seq !== loadSeq) return;
      items = next;

      let index = 0;
      if (preserveId != null) {
        const found = next.findIndex((item) => item.id === preserveId);
        if (found >= 0) index = found;
      }
      selected = next.length ? Math.min(index, next.length - 1) : 0;
      reportSelection();
      void loadThumbs(next);
      void loadFileAssets(next);
    } catch (err) {
      console.error("加载历史失败", err);
    }
  }

  /** 图片条目按需拉取缩略图，并发请求，避免一张张排队等。 */
  async function loadThumbs(list: Item[]) {
    await Promise.all(
      list.map(async (item) => {
        if (item.kind !== "image" || thumbs[item.id]) return;
        try {
          const url = await invoke<string | null>("get_item_image", {
            itemId: item.id,
            size: 512,
          });
          if (url) thumbs[item.id] = url;
          else thumbMiss[item.id] = true;
        } catch (err) {
          console.error("加载缩略图失败", err);
          thumbMiss[item.id] = true;
        }
      }),
    );
  }

  /** 把「还有多少缩略图没加载完」同步给后端：>0 时松手会留住面板，等进度条走完再粘贴。 */
  function reportPendingLoads() {
    void invoke("set_pending_file_loads", { count: pendingFileLoads });
  }

  /** 文件条目按需拉取系统图标 / 图片文件缩略图，按路径缓存。 */
  async function loadFileAssets(list: Item[]) {
    await Promise.all(
      list.map(async (item) => {
        if (item.kind !== "files") return;
        const path = filePath(item);
        if (!path) return;

        // 图片文件直接取内容缩略图，失败再回退到系统图标
        if (isImageFile(item)) {
          if (fileImages[path]) return;
          const url = await loadFileImageOnce(path);
          if (url) {
            fileImages[path] = url;
            return;
          }
        }

        if (fileIcons[path]) return;
        try {
          const url = await invoke<string | null>("get_file_icon", {
            path,
            size: 128,
          });
          if (url) fileIcons[path] = url;
        } catch (err) {
          console.error("加载文件图标失败", err);
        }
      }),
    );
  }

  /** 同一路径只真正加载一次；并发调用共享同一个 Promise，避免重复读大文件互相覆盖进度条。 */
  function loadFileImageOnce(path: string): Promise<string | null> {
    const existing = fileImageLoads.get(path);
    if (existing) return existing;

    // 先记数并上报，再真正发请求：抢在松手之前告诉后端「还有东西没加载完」
    pendingFileLoads += 1;
    reportPendingLoads();

    const task = invoke<string | null>("get_file_image", { path, size: 512 })
      .catch((err) => {
        console.error("加载图片文件失败", err);
        return null;
      })
      .finally(() => {
        fileImageLoads.delete(path);
        pendingFileLoads = Math.max(0, pendingFileLoads - 1);
        reportPendingLoads();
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
    return item.text
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean);
  }

  function filePath(item: Item): string {
    return filePaths(item)[0] ?? item.preview;
  }

  function fileName(item: Item): string {
    const path = filePath(item);
    return path.split("/").pop() || path;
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
    const item = items[selected];
    void invoke("set_selection", { itemId: item ? item.id : 0 });
  }

  function select(index: number) {
    if (!items.length) return;
    const next = Math.min(Math.max(index, 0), items.length - 1);
    if (next === selected) return;
    selected = next;
    reportSelection();
  }

  async function paste(item: Item | undefined) {
    if (!item) return;
    try {
      await invoke("paste_item", { itemId: item.id });
    } catch (err) {
      console.error("粘贴失败", err);
    }
  }

  async function togglePin(item: Item, event: MouseEvent) {
    event.stopPropagation();
    try {
      await invoke("pin_item", { itemId: item.id, pinned: !item.pinned });
      await load(query, item.id);
    } catch (err) {
      console.error("固定失败", err);
    }
  }

  function onTileKeydown(event: KeyboardEvent, item: Item) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      void paste(item);
    }
  }

  function onSearchInput() {
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      void load(query, items[selected]?.id);
    }, 120);
  }

  /** 清空搜索框并恢复完整列表。 */
  function clearQuery() {
    if (!query) return;
    query = "";
    if (debounceTimer) clearTimeout(debounceTimer);
    void load("", items[selected]?.id);
    focusSearch();
  }

  function onKeydown(event: KeyboardEvent) {
    // 等大文件加载/粘贴期间锁住面板：只允许 Esc 取消，其余按键一律吞掉
    if (awaitingPaste) {
      event.preventDefault();
      if (event.key === "Escape") void invoke("hide_panel");
      return;
    }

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
        void invoke("hide_panel");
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
        void paste(items[selected]);
        return;
    }

    if (!meta && query === "" && /^[0-9]$/.test(event.key)) {
      const number = Number(event.key);
      const index = number === 0 ? 9 : number - 1;
      if (index < items.length) {
        event.preventDefault();
        select(index);
      }
    }
  }

  /** 悬停：记录当前方块，并计算预览大块的位置。 */
  function onHover(item: Item, index: number) {
    cancelLeave();
    select(index);
    hoverId = item.id;
    previewFailed = false;
    resetPreviewGesture();

    if (item.kind === "image") {
      const cached = thumbs[item.id];
      bigImage = cached ?? null;
      if (!cached) {
        void invoke<string | null>("get_item_image", {
          itemId: item.id,
          size: 640,
        })
          .then((url) => {
            if (hoverId !== item.id) return;
            if (url) bigImage = url;
            else previewFailed = true;
          })
          .catch(() => {
            if (hoverId === item.id) previewFailed = true;
          });
      }
    } else if (hasImagePreview(item)) {
      bigImage = fileImages[filePath(item)];
    } else {
      bigImage = null;
    }

    positionCard(index);
  }

  /**
   * 计算「贴边展开」的正方形预览：
   * - 上排方块：大正方形从面板顶边向下展开
   * - 下排方块：大正方形从面板底边向上展开
   * 水平方向以触发方块为中心，缩放锚点也跟着放在方块对应的横向位置。
   */
  function positionCard(index: number) {
    const tile = tileEls[index];
    const stage = stageEl;
    if (!tile || !stage) return;

    const pr = stage.getBoundingClientRect();
    const tr = tile.getBoundingClientRect();
    const panelW = pr.width;
    const centerX = tr.left + tr.width / 2 - pr.left;

    // 正方形居中于方块，并夹在面板内，避免贴到圆角
    const left = Math.max(
      8,
      Math.min(panelW - PREVIEW - 8, centerX - PREVIEW / 2),
    );
    const originX = (((centerX - left) / PREVIEW) * 100).toFixed(2);

    const row = Math.floor(index / COLS);
    cardEdge = row === 0 ? "top" : "bottom";

    cardStyle = `left:${left.toFixed(2)}px; --ox:${originX}%;`;
  }

  function onLeave() {
    cancelLeave();
    hoverId = null;
    bigImage = null;
    resetPreviewGesture();
  }

  /** 离开方块/大块后延迟收起，留出鼠标移进大块的时间，避免中途闪一下消失。 */
  function scheduleLeave() {
    cancelLeave();
    leaveTimer = setTimeout(() => {
      hoverId = null;
      bigImage = null;
    }, 180);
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
  async function handleShow(payload?: { stageX?: number; stageY?: number }) {
    const seq = ++showSeq;
    // 窗口已铺满整屏，舞台按后端算好的鼠标位置摆放
    stageX = payload?.stageX ?? 0;
    stageY = payload?.stageY ?? 0;
    shown = false;
    loading = true;
    previewFailed = false;
    awaitingPaste = false;
    query = "";
    hoverId = null;
    bigImage = null;
    // 与后端同步清零：上一轮可能在页面刷新/中断时留下了未归零的计数
    pendingFileLoads = 0;
    reportPendingLoads();
    // 不能清空 fileProgress：缩略图可能在面板还没打开时就开始加载了（剪贴板入库触发），
    // 清空会让「读阶段」的进度条消失，而 decode 阶段长时间不再发事件，
    // 于是整个解码期间进度条都是空的。

    await tick();
    await nextPaint();
    if (seq !== showSeq) return;

    await invoke("reveal_panel");
    shown = true;
    focusSearch();

    await load("");
    if (seq !== showSeq) return;
    loading = false;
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

  function previewText(item: Item) {
    return item.text || item.preview;
  }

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
    if (!el || event.ctrlKey) return;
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

  onMount(async () => {
    noiseTex = makeNoiseTexture();
    unlisteners.push(
      await listen<{ stageX: number; stageY: number }>(
        "clip://show-panel",
        (event) => handleShow(event.payload),
      ),
    );
    unlisteners.push(
      await listen("clip://hide-panel", () => {
        awaitingPaste = false;
        searchEl?.blur();
        // 窗口关闭后搜索内容自动清空，下次打开是干净的
        query = "";
        onLeave();
      }),
    );
    unlisteners.push(
      await listen("clip://awaiting-paste", () => {
        // 后端已收到松手，但缩略图还在加载：切到居中加载遮罩，加载完会自动粘贴并关面板
        awaitingPaste = true;
      }),
    );
    unlisteners.push(
      await listen("clip://items-updated", () => {
        void load(query, items[selected]?.id);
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
    window.addEventListener("focus", focusSearch);
    await load("");
  });

  onDestroy(() => {
    unlisteners.forEach((unlisten) => unlisten());
    unlisteners = [];
    window.removeEventListener("keydown", onKeydown);
    window.removeEventListener("focus", focusSearch);
    if (debounceTimer) clearTimeout(debounceTimer);
    if (focusTimer) clearTimeout(focusTimer);
    if (leaveTimer) clearTimeout(leaveTimer);
    resetPreviewPull();
  });
</script>

<main
  class="panel"
  class:shown
  class:busy={overlayOn}
  class:cover-top={hovered !== null && cardEdge === "top"}
  style={panelStyle}
>
  <div class="stage" bind:this={stageEl}>
  <header>
    <div class="brand">
      <span class="mark">C</span>
      <h1>Cliparo</h1>
      <span class="count">{loading ? "载入中" : items.length}</span>
    </div>
    <span class="hint"><kbd>Esc</kbd></span>
  </header>

  <div class="search-wrap">
    <svg class="search-icon" viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="7" cy="7" r="4.5" />
      <path d="M10.5 10.5 14 14" />
    </svg>
    <input
      bind:this={searchEl}
      bind:value={query}
      oninput={onSearchInput}
      class="search"
      placeholder="搜索剪贴板历史"
      spellcheck="false"
      autocomplete="off"
    />
    {#if query}
      <button
        class="search-clear"
        title="清空搜索"
        aria-label="清空搜索"
        onclick={clearQuery}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path d="M4.5 4.5l7 7M11.5 4.5l-7 7" />
        </svg>
      </button>
    {/if}
  </div>

  <div class="grid" role="listbox" aria-label="剪贴板历史">
    {#if loading}
      {#each Array.from({ length: 10 }) as _, index (index)}
        <div
          class="tile skeleton"
          style={`--d:${index}`}
          aria-hidden="true"
        ></div>
      {/each}
    {:else}
      {#each items as item, index (item.id)}
        <div
          class="tile"
          class:selected={index === selected}
          class:media={item.kind === "image" || hasImagePreview(item)}
          style={`--d:${index}`}
          role="option"
          aria-selected={index === selected}
          tabindex="-1"
          bind:this={tileEls[index]}
          onclick={() => paste(item)}
          onkeydown={(event) => onTileKeydown(event, item)}
          onmouseenter={() => onHover(item, index)}
          onmouseleave={scheduleLeave}
        >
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
                <span class="file-name">{fileName(item)}</span>
                <span class="file-type">{fileMetaText(item)}</span>
              </div>
            {:else}
              <span class="tile-text">{item.preview || item.text}</span>
            {/if}
          </div>

          {#if progressOf(item)}
            <span
              class="file-progress"
              class:indeterminate={progressOf(item)?.phase === "decode"}
            >
              <span class="fp-fill" style={progressStyle(item)}></span>
            </span>
          {/if}

          <div class="tile-caption">
            <span class="cap-time">{relativeTime(item.createdAt)}</span>
            {#if item.pinned}
              <svg class="cap-pin" viewBox="0 0 16 16" aria-label="已固定">
                <path d="M9.5 1.5 14.5 6.5 12.8 8.2 11.6 7 7.9 10.7 8.4 13.4 7 14.8 1.2 9 2.6 7.6 5.3 8.1 9 4.4 7.8 3.2Z" />
              </svg>
            {/if}
          </div>

          <div class="tile-actions">
            <button
              class="icon-btn"
              title={item.pinned ? "取消固定" : "固定"}
              onclick={(event) => togglePin(item, event)}
            >
              <svg viewBox="0 0 16 16" class:on={item.pinned}>
                <path d="M9.5 1.5 14.5 6.5 12.8 8.2 11.6 7 7.9 10.7 8.4 13.4 7 14.8 1.2 9 2.6 7.6 5.3 8.1 9 4.4 7.8 3.2Z" />
              </svg>
            </button>
          </div>
        </div>
      {:else}
        <div class="empty">
          {#if query}
            没有匹配「{query}」的记录
          {:else}
            复制点什么，历史会出现在这里
          {/if}
        </div>
      {/each}
    {/if}
  </div>

  {#if hovered}
    {#key hovered.id}
      <div
        class="preview"
        class:edge-top={cardEdge === "top"}
        class:edge-bottom={cardEdge === "bottom"}
        style={cardStyle}
        aria-hidden="true"
        onmouseenter={cancelLeave}
        onmouseleave={scheduleLeave}
      >
        {#if hovered.kind === "image" || hasImagePreview(hovered)}
          <div class="pv-media">
            {#if bigImage}
              <img src={bigImage} alt="" />
            {:else if previewFailed}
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
            <span class="pv-file-name">{fileName(hovered)}</span>
            <span class="pv-file-type">{fileMetaText(hovered)}</span>
            <span class="pv-file-path">{filePath(hovered)}</span>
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
          >{previewText(hovered)}</div>
        {/if}
      </div>
    {/key}
  {/if}
  </div>

  {#if overlayOn}
    <div class="load-overlay" aria-live="polite" aria-busy="true">
      <div class="load-card">
        <span class="load-title">正在准备粘贴</span>
        <span class="load-track" class:indeterminate={overlayProgress.indeterminate}>
          <span
            class="load-fill"
            style={overlayProgress.indeterminate ? undefined : `width:${overlayProgress.pct}%`}
          ></span>
        </span>
        <span class="load-meta">
          {overlayProgress.decoding
            ? "解码中…"
            : overlayProgress.indeterminate
              ? "处理中…"
              : `${overlayProgress.pct}%`}
        </span>
      </div>
    </div>
  {/if}
</main>

<style>
  .panel {
    --accent: #4c8dff;
    --accent-soft: rgba(76, 141, 255, 0.16);
    --ink: rgba(247, 248, 252, 0.94);
    --ink-2: rgba(247, 248, 252, 0.46);
    --ink-3: rgba(247, 248, 252, 0.26);
    --tile: rgba(26, 27, 33, 0.97);
    --tile-hover: rgba(41, 42, 50, 0.98);
    box-sizing: border-box;
    /* 窗口铺满整屏：透明背景仍然接收所有点击，挡住后面的 App */
    position: fixed;
    inset: 0;
    width: 100vw;
    height: 100vh;
    /* 窗口整体透明：没有外框、没有底板，只有十块浮在桌面上 */
    background: transparent;
    color: var(--ink);
    overflow: hidden;
    font-family:
      -apple-system, BlinkMacSystemFont, "SF Pro Text", "Helvetica Neue",
      sans-serif;
    -webkit-font-smoothing: antialiased;
    pointer-events: auto;
  }

  /* 内容舞台：按鼠标位置摆放，保持原来的十块布局与预览空间 */
  .stage {
    box-sizing: border-box;
    position: absolute;
    left: var(--stage-x, 0px);
    top: var(--stage-y, 0px);
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: 592px;
    height: 642px;
    padding: 16px;
    /* 舞台的透明留白不吞事件，交给铺满整屏的面板去挡 */
    pointer-events: none;
  }

  /* 加载缩略图时：整个面板内容虚化，只留中心加载条 */
  .panel.busy .stage {
    filter: blur(10px) saturate(0.9);
    opacity: 0.55;
    transition:
      filter 0.18s ease,
      opacity 0.18s ease;
    pointer-events: none;
  }

  /* 加载遮罩：与舞台同位置，进度条居中显示在内容上 */
  .load-overlay {
    position: absolute;
    left: var(--stage-x, 0px);
    top: var(--stage-y, 0px);
    width: 592px;
    height: 642px;
    /* 高过预览层，锁面板时任何内容都不能压在进度条上 */
    z-index: 60;
    display: flex;
    align-items: center;
    justify-content: center;
    background: transparent;
    pointer-events: auto;
  }

  .load-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 18px 22px;
    border-radius: 14px;
    background: rgba(24, 26, 34, 0.86);
    border: 1px solid rgba(255, 255, 255, 0.08);
    box-shadow: 0 18px 48px rgba(0, 0, 0, 0.42);
  }

  .load-title {
    font-size: 12px;
    letter-spacing: 0.02em;
    color: var(--ink-2);
  }

  .load-track {
    position: relative;
    display: block;
    width: 180px;
    height: 4px;
    border-radius: 999px;
    overflow: hidden;
    background: rgba(255, 255, 255, 0.12);
  }

  .load-fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--accent);
    transition: width 0.16s linear;
  }

  .load-track.indeterminate .load-fill {
    width: 100%;
    background-color: rgba(76, 141, 255, 0.55);
    background-image: linear-gradient(
      90deg,
      transparent 0%,
      rgba(255, 255, 255, 0.8) 50%,
      transparent 100%
    );
    background-size: 40% 100%;
    background-repeat: no-repeat;
    animation: fp-shimmer 1.1s ease-in-out infinite;
  }

  .load-meta {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }

  header {
    position: relative;
    z-index: 1;
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    height: 24px;
    /* 标题和搜索框一起下移，贴着十块，顶部整块留给预览 */
    margin-top: 112px;
    text-shadow: 0 1px 4px rgba(0, 0, 0, 0.55);
    transition: opacity 0.18s ease;
  }

  /* 上排预览会盖住标题与搜索栏，让它们淡出，避免半截露在外面 */
  .panel.cover-top header,
  .panel.cover-top .search-wrap {
    opacity: 0;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .mark {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border-radius: 6px;
    background: var(--accent);
    color: #fff;
    font-size: 10px;
    font-weight: 700;
    box-shadow: 0 4px 12px rgba(76, 141, 255, 0.35);
  }

  h1 {
    margin: 0;
    color: var(--ink);
    font-size: 14px;
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  .count {
    color: var(--ink-3);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
  }

  .hint {
    color: var(--ink-3);
    font-size: 10.5px;
  }

  .search-wrap {
    position: relative;
    z-index: 1;
    display: flex;
    flex: none;
    align-items: center;
    height: 36px;
    /* 紧贴十块上方 */
    margin-top: 0;
    pointer-events: auto;
    transition: opacity 0.18s ease;
  }

  .search-icon {
    position: absolute;
    left: 11px;
    width: 14px;
    height: 14px;
    fill: none;
    stroke: var(--ink-3);
    stroke-width: 1.6;
    stroke-linecap: round;
    pointer-events: none;
  }

  .search {
    box-sizing: border-box;
    width: 100%;
    height: 36px;
    padding: 0 36px 0 32px;
    border: none;
    border-radius: 12px;
    outline: none;
    background: rgba(19, 20, 25, 0.95);
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.28);
    color: var(--ink);
    font-size: 13px;
    font-family: inherit;
    user-select: text;
    transition:
      background 0.18s ease,
      box-shadow 0.18s ease;
  }

  .search:focus {
    background: rgba(24, 25, 31, 0.98);
    box-shadow:
      0 0 0 1px rgba(76, 141, 255, 0.55),
      0 6px 18px rgba(0, 0, 0, 0.28);
  }

  .search::placeholder {
    color: rgba(247, 248, 252, 0.35);
  }

  .search-clear {
    position: absolute;
    top: 50%;
    right: 8px;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: none;
    border-radius: 6px;
    background: transparent;
    cursor: pointer;
    transform: translateY(-50%);
  }

  .search-clear:hover {
    background: rgba(255, 255, 255, 0.14);
  }

  .search-clear svg {
    width: 11px;
    height: 11px;
    fill: none;
    stroke: rgba(247, 248, 252, 0.55);
    stroke-width: 1.7;
    stroke-linecap: round;
  }

  .grid {
    position: relative;
    z-index: 1;
    display: grid;
    flex: none;
    grid-template-columns: repeat(5, 104px);
    grid-template-rows: repeat(2, 104px);
    gap: 10px;
    justify-content: center;
    pointer-events: auto;
  }

  .tile {
    box-sizing: border-box;
    position: relative;
    display: flex;
    flex-direction: column;
    width: 104px;
    height: 104px;
    border-radius: 16px;
    background: var(--tile);
    box-shadow: 0 10px 24px rgba(0, 0, 0, 0.35);
    overflow: hidden;
    cursor: pointer;
    user-select: none;
    transition:
      background 0.18s ease,
      box-shadow 0.22s ease,
      transform 0.22s cubic-bezier(0.2, 0.9, 0.3, 1.1);
  }

  /* 入场：方块依次浮起；backwards 让结束后恢复基础态，悬停位移才生效 */
  .panel.shown .tile {
    animation: rise 420ms cubic-bezier(0.2, 0.9, 0.3, 1) backwards;
    animation-delay: calc(var(--d, 0) * 16ms + 40ms);
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(10px) scale(0.985);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }

  .tile:hover {
    z-index: 2;
    background: var(--tile-hover);
    box-shadow: 0 16px 34px rgba(0, 0, 0, 0.45);
    transform: translateY(-2px);
  }

  .tile.selected {
    background:
      linear-gradient(rgba(76, 141, 255, 0.22), rgba(76, 141, 255, 0.22)),
      var(--tile);
    box-shadow:
      0 0 0 1px rgba(76, 141, 255, 0.7),
      0 12px 28px rgba(10, 40, 90, 0.45);
  }

  /* 骨架屏：噪声底纹 + 呼吸 + 扫光 */
  .tile.skeleton {
    background: var(--tile);
    pointer-events: none;
    cursor: default;
  }

  .tile.skeleton::before,
  .tile-img.sk-img::before {
    content: "";
    position: absolute;
    inset: 0;
    background-image: var(--tex);
    background-size: 150% 150%;
    /* 每块错开一点，十块不会长得一模一样 */
    background-position: calc(18% + var(--d, 0) * 8%) calc(26% + var(--d, 0) * 6%);
    opacity: 0.16;
    animation: sk-breathe 2.6s ease-in-out infinite alternate;
    animation-delay: calc(var(--d, 0) * 70ms);
  }

  .tile.skeleton::after,
  .tile-img.sk-img::after {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(
      115deg,
      transparent 18%,
      rgba(255, 255, 255, 0.09) 46%,
      transparent 72%
    );
    transform: translateX(-130%);
    animation: sk-sweep 1.5s cubic-bezier(0.4, 0, 0.2, 1) infinite;
    animation-delay: calc(var(--d, 0) * 90ms);
  }

  @keyframes sk-breathe {
    from {
      opacity: 0.1;
      transform: scale(1);
    }
    to {
      opacity: 0.26;
      transform: scale(1.06);
    }
  }

  @keyframes sk-sweep {
    to {
      transform: translateX(130%);
    }
  }

  .tile-img.sk-img {
    position: relative;
    display: block;
    overflow: hidden;
    border-radius: 0;
    background: rgba(255, 255, 255, 0.045);
  }

  /* 内容层铺满整块，时间/固定角标改为浮层，不再挤占底部高度 */
  .tile-body {
    position: absolute;
    inset: 0;
    display: flex;
    padding: 9px;
  }

  /* 图片直接铺满，不留内边距 */
  .tile.media .tile-body {
    padding: 0;
  }

  .tile-text {
    display: -webkit-box;
    overflow: hidden;
    color: var(--ink);
    font-size: 12px;
    line-height: 1.4;
    word-break: break-word;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 5;
    line-clamp: 5;
  }

  .tile.selected .tile-text {
    color: #fff;
  }

  .tile-img {
    width: 100%;
    height: 100%;
    border-radius: 0;
    object-fit: cover;
  }

  .tile-img.placeholder {
    display: grid;
    place-items: center;
    background: rgba(255, 255, 255, 0.04);
    color: var(--ink-3);
    font-size: 10px;
  }

  /* 文件：图标 + 文件名 + 类型，纵向填满整块 */
  .file-tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    width: 100%;
    height: 100%;
  }

  .file-icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 36px;
    height: 36px;
  }

  .file-icon img {
    width: 36px;
    height: 36px;
    object-fit: contain;
    filter: drop-shadow(0 4px 10px rgba(0, 0, 0, 0.4));
  }

  .file-ext {
    display: grid;
    place-items: center;
    box-sizing: border-box;
    width: 36px;
    height: 36px;
    padding: 2px;
    border-radius: 9px;
    background: rgba(255, 255, 255, 0.08);
    color: var(--ink-2);
    font-size: 8.5px;
    font-weight: 600;
    letter-spacing: 0.02em;
    line-height: 1.1;
    text-align: center;
    word-break: break-all;
  }

  .file-name {
    display: -webkit-box;
    max-width: 100%;
    overflow: hidden;
    color: var(--ink);
    font-size: 10px;
    line-height: 1.3;
    text-align: center;
    /* 优先在连字符/空格处换行，其次才拆单词 */
    overflow-wrap: break-word;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .file-type {
    max-width: 100%;
    overflow: hidden;
    color: var(--ink-3);
    font-size: 9px;
    line-height: 1.2;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .tile.selected .file-name {
    color: #fff;
  }

  /* 文件缩略图加载进度条：读取阶段显示百分比，解码阶段来回滑动 */
  .file-progress {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    z-index: 4;
    height: 3px;
    background: rgba(255, 255, 255, 0.12);
    overflow: hidden;
  }

  .fp-fill {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.12s linear;
  }

  /* decode 阶段没有细粒度进度：整条底色常亮 + 一道流光反复扫过 */
  .file-progress.indeterminate .fp-fill {
    width: 100%;
    background-color: rgba(76, 141, 255, 0.55);
    background-image: linear-gradient(
      90deg,
      transparent 0%,
      rgba(255, 255, 255, 0.8) 50%,
      transparent 100%
    );
    background-size: 40% 100%;
    background-repeat: no-repeat;
    animation: fp-shimmer 1.1s ease-in-out infinite;
  }

  @keyframes fp-shimmer {
    from {
      background-position: -40% 0;
    }
    to {
      background-position: 140% 0;
    }
  }

  /* 角标浮在内容之上，不占布局高度 */
  .tile-caption {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 16px 9px 7px;
    color: var(--ink-2);
    font-size: 10px;
    line-height: 1.2;
    pointer-events: none;
  }

  /* 悬停时才铺一层暗角，保证时间可读，平时不压内容 */
  .tile-caption::before {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(180deg, transparent, rgba(0, 0, 0, 0.62));
    opacity: 0;
    transition: opacity 0.16s ease;
  }

  .tile:hover .tile-caption::before {
    opacity: 1;
  }

  /* 时间只在鼠标悬停时出现 */
  .cap-time {
    position: relative;
    flex: none;
    margin-left: auto;
    opacity: 0;
    transition: opacity 0.16s ease;
  }

  .tile:hover .cap-time {
    opacity: 1;
  }

  .cap-pin {
    position: relative;
    flex: none;
    width: 9px;
    height: 9px;
    fill: var(--accent);
    filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.7));
  }

  .tile-actions {
    position: absolute;
    top: 7px;
    right: 7px;
    z-index: 3;
    display: flex;
    gap: 2px;
    padding: 3px;
    border-radius: 9px;
    background: rgba(16, 17, 22, 0.72);
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35);
    backdrop-filter: blur(12px);
    opacity: 0;
    transform: translateY(-4px) scale(0.96);
    transition:
      opacity 0.16s ease,
      transform 0.16s ease;
    pointer-events: none;
  }

  .tile:hover .tile-actions {
    opacity: 1;
    transform: none;
    pointer-events: auto;
  }

  .icon-btn {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: none;
    border-radius: 6px;
    background: transparent;
    cursor: pointer;
  }

  .icon-btn:hover {
    background: rgba(255, 255, 255, 0.14);
  }

  .icon-btn svg {
    width: 12px;
    height: 12px;
    fill: rgba(255, 255, 255, 0.62);
  }

  .icon-btn svg.on {
    fill: var(--accent);
  }

  .empty {
    grid-column: 1 / -1;
    grid-row: 1 / -1;
    display: grid;
    place-items: center;
    color: var(--ink-3);
    font-size: 12px;
    letter-spacing: 0.01em;
    text-align: center;
    text-shadow: 0 1px 4px rgba(0, 0, 0, 0.6);
  }

  kbd {
    padding: 1px 5px;
    border-radius: 5px;
    background: rgba(0, 0, 0, 0.35);
    color: rgba(247, 248, 252, 0.6);
    font-family: inherit;
    font-size: 9.5px;
  }

  .preview {
    box-sizing: border-box;
    position: absolute;
    z-index: 40;
    width: 200px;
    height: 200px;
    overflow: hidden;
    border-radius: 18px;
    background: rgba(14, 15, 19, 0.98);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.55);
    backdrop-filter: blur(24px);
    /* 允许鼠标移进预览里，移进去后保持不消失 */
    pointer-events: auto;
    will-change: transform;
  }

  /* 上排：贴着面板顶边，向下展开 */
  .preview.edge-top {
    top: 0;
    transform-origin: var(--ox, 50%) 0%;
    animation: unfold 420ms cubic-bezier(0.22, 0.9, 0.3, 1) both;
  }

  /* 下排：贴着面板底边，向上展开 */
  .preview.edge-bottom {
    bottom: 0;
    transform-origin: var(--ox, 50%) 100%;
    animation: unfold 420ms cubic-bezier(0.22, 0.9, 0.3, 1) both;
  }

  /* 从贴边处挤出来：先横向收窄、压扁，再铺满并轻微过冲 */
  @keyframes unfold {
    0% {
      transform: scaleX(0.32) scaleY(0.02);
      opacity: 0.25;
    }
    40% {
      transform: scaleX(1.03) scaleY(1.08);
      opacity: 1;
    }
    68% {
      transform: scaleX(0.99) scaleY(0.97);
    }
    100% {
      transform: scale(1);
      opacity: 1;
    }
  }

  .pv-media {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    overflow: hidden;
    background: rgba(255, 255, 255, 0.03);
  }

  .pv-media img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  /* 文件预览：大图标 + 文件名 + 类型 + 完整路径 */
  .preview-file {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    width: 100%;
    height: 100%;
    padding: 16px 14px;
    text-align: center;
  }

  .pv-file-icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 64px;
    height: 64px;
    margin-bottom: 2px;
  }

  .pv-file-icon img {
    width: 64px;
    height: 64px;
    object-fit: contain;
    filter: drop-shadow(0 8px 18px rgba(0, 0, 0, 0.45));
  }

  .pv-file-icon .file-ext {
    width: 64px;
    height: 64px;
    border-radius: 14px;
    font-size: 12px;
  }

  .pv-file-name {
    display: -webkit-box;
    max-width: 100%;
    overflow: hidden;
    color: var(--ink);
    font-size: 13px;
    font-weight: 600;
    line-height: 1.35;
    word-break: break-all;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .pv-file-type {
    color: var(--accent);
    font-size: 10.5px;
    font-weight: 500;
  }

  .pv-file-path {
    display: -webkit-box;
    max-width: 100%;
    overflow: hidden;
    color: var(--ink-3);
    font-size: 9.5px;
    line-height: 1.4;
    word-break: break-all;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  /* 预览大图还没解码完时的骨架光场 */
  .sk-fill {
    position: absolute;
    inset: 0;
    background-image: var(--tex);
    background-size: 160% 160%;
    background-position: 50% 50%;
    opacity: 0.18;
    animation: sk-breathe 2.6s ease-in-out infinite alternate;
  }

  .sk-fill::after {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(
      115deg,
      transparent 18%,
      rgba(255, 255, 255, 0.1) 46%,
      transparent 72%
    );
    transform: translateX(-130%);
    animation: sk-sweep 1.6s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }

  .preview-loading {
    position: relative;
    z-index: 1;
    color: rgba(247, 248, 252, 0.5);
    font-size: 11.5px;
  }

  .preview-text {
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    padding: 16px;
    /* 鼠标放在放大预览上时，可以上下滚动看完整内容 */
    overflow-y: auto;
    overscroll-behavior: contain;
    will-change: transform;
    color: rgba(247, 248, 252, 0.88);
    font-size: 13.5px;
    line-height: 1.6;
    white-space: pre-wrap;
    word-break: break-word;
    overflow-wrap: anywhere;
    scrollbar-width: thin;
    scrollbar-color: rgba(247, 248, 252, 0.22) transparent;
  }

  .preview-text::-webkit-scrollbar {
    width: 6px;
  }

  .preview-text::-webkit-scrollbar-track {
    background: transparent;
  }

  .preview-text::-webkit-scrollbar-thumb {
    border-radius: 3px;
    background: rgba(247, 248, 252, 0.22);
  }

  .preview-text::-webkit-scrollbar-thumb:hover {
    background: rgba(247, 248, 252, 0.36);
  }
</style>
