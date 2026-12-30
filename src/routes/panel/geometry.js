export const COLS = 5;
export const TILE = 104;
export const GAP = 10;
const STAGE = 592;
const TOP = 152;
const CONTENT_HEIGHT = 278;
const PREVIEW_GAP = 12;
const MARGIN = 8;

/** @param {number} width @param {number} height @param {number} x @param {number} y
 * @param {[number, number, number, number] | null} [workArea] 显示器内的逻辑坐标和尺寸
 */
export function panelLayout(width, height, x, y, workArea) {
  const [left, upper, workWidth, workHeight] = workArea ?? [0, 0, width, height];
  const availableWidth = Math.min(workWidth, width - left);
  const availableHeight = Math.min(workHeight, height - upper);
  if (availableWidth <= 0 || availableHeight <= 0) {
    return { x: 0, y: 0, scale: 1, preview: 200 };
  }
  // 缩放只用于空间不足的小屏，保留五列和数字键映射。
  const scale = Math.min(1, availableWidth / STAGE, availableHeight / 548);
  const room = availableHeight / scale - CONTENT_HEIGHT;
  const preview = Math.min(200, Math.floor(room / 2 - PREVIEW_GAP - MARGIN));
  const reserve = (preview + PREVIEW_GAP + MARGIN) * scale;
  const lowest = upper + availableHeight - reserve - CONTENT_HEIGHT * scale;
  const top = Math.max(upper + reserve, Math.min(y + TOP * scale, lowest));
  return {
    x: Math.max(left, Math.min(x, left + availableWidth - STAGE * scale)),
    y: top - TOP * scale,
    scale,
    preview,
  };
}

/** @param {number} index @param {number} size */
export function previewPosition(index, size) {
  const center = 16 + (index % COLS) * (TILE + GAP) + TILE / 2;
  const left = Math.max(MARGIN, Math.min(STAGE - size - MARGIN, center - size / 2));
  return {
    left,
    top: index < COLS ? TOP - PREVIEW_GAP - size : TOP + CONTENT_HEIGHT + PREVIEW_GAP,
    origin: center - left,
  };
}
