import { COLS, GAP, TILE } from "./geometry.js";

const HALF = TILE / 2;
const CORNER = 25;
const { abs, cos, exp, max, min, PI, round, sin, SQRT2 } = Math;
export const BLEED = 32;

export type Lens = { x: number; y: number; width: number; height: number; radius: number };
type Grid = {
  ids: number[];
  index: number;
  enabled: boolean;
  sync: (lenses: Map<HTMLElement, Lens>) => void;
};
type Contact = { distance: number; offset: number; reach: number; waist: number; bend: number };
type Body = {
  x: number; y: number; w: number; h: number; radius: number;
  contentX: number; contentY: number; roundX: number; roundY: number; bow: number;
  edges: Map<number, Contact>;
};

function body(): Body {
  return {
    x: 0, y: 0, w: HALF, h: HALF, radius: CORNER,
    contentX: 0, contentY: 0, roundX: 0, roundY: 0, bow: 0, edges: new Map(),
  };
}

function smooth(from: number, to: number, value: number) {
  const t = min(1, max(0, (value - from) / (to - from)));
  return t * t * (3 - 2 * t);
}

// 从卡片中心到直边或圆角顶点的距离。
function rim(direction: number) {
  return direction % 2 ? (HALF - CORNER) * SQRT2 + CORNER : HALF;
}

type Spring = { value: number; velocity: number };
type Phase = "tracking" | "crossing" | "joined" | "free";
type Pair = {
  from: HTMLElement; to: HTMLElement; direction: number; adjacent: boolean;
  phase: Phase; reach: number; aim: number; depth: number; speed: number;
  strain: number; leaving: boolean; retreat?: Spring;
  tip: Spring; side: Spring; front: Spring; back: Spring; contact: Spring;
};

function spring(value = 0, velocity = 0): Spring {
  return { value, velocity };
}

// 每个自由度保留速度。变向时只改变受力，已有位移和速度都连续。
function follow(s: Spring, target: number, frequency: number, damping: number, dt: number) {
  s.velocity += (frequency * frequency * (target - s.value) - 2 * damping * frequency * s.velocity) * dt;
  s.value += s.velocity * dt;
  if (abs(target - s.value) + abs(s.velocity) / frequency > .002) return true;
  s.value = target;
  s.velocity = 0;
  return false;
}

function advance(p: Pair, elapsed: number) {
  if (p.retreat && (p.phase === "free" || p.retreat.value < .05)) p.retreat = undefined;
  // 子步长让 60 Hz、120 Hz 和偶发掉帧时的弹性一致。
  const steps = max(1, Math.ceil(elapsed * 240));
  const dt = elapsed / steps;
  let moving = false;
  for (let i = 0; i < steps; i++) {
    const free = p.phase === "free";
    const target = free || p.retreat ? 0 : p.reach;
    moving = follow(p.tip, target, free ? 31 : 43 + 15 * p.speed, free ? .68 : .81, dt);
    if (free && p.tip.value < 0) p.tip = spring();
    moving = follow(p.side, p.aim, 31, .78, dt) || moving;
    if (p.phase === "crossing" && p.tip.value >= .991) {
      p.phase = "joined";
      p.tip = spring(1);
    }
    const joined = p.phase === "joined";
    moving = follow(p.contact, joined ? 1 : 0, joined ? 45 : 54, .94, dt) || moving;
    if (joined) {
      // 移入越深，液颈越快变细。浅停时靠表面张力缓慢收口。
      const pull = 1.62 + 3.1 * p.depth + 2.4 * p.speed + (p.leaving ? 8 : 0);
      p.strain = min(1, p.strain + dt * pull * p.contact.value);
      if (p.strain === 1) {
        p.phase = "free";
        p.front.velocity -= 6 + p.speed * 4;
      }
    }
    const shoulder = p.tip.value - 2.45 * smooth(.05, .82, p.strain);
    const damping = free ? (p.leaving ? .87 : .46) : .69;
    moving = follow(p.front, free ? 0 : shoulder, free ? 20 : 27, damping, dt) || moving;
    moving = follow(p.back, p.front.value, 21, .72, dt) || moving;
    p.speed *= exp(-5.8 * dt);
  }
  return moving || p.phase === "joined" || p.phase === "crossing";
}

// 前肩先走，后缘和内容由另一根弹簧带动。接收卡在触碰后才顺势轻微让开。
function pull(b: Body, p: Pair, source: boolean) {
  const { direction, adjacent } = p;
  const ux = cos(direction * PI / 4), uy = sin(direction * PI / 4);
  const reach = min(1, max(0, p.tip.value));
  const contact = max(0, p.contact.value);
  const front = p.front.value, back = p.back.value;
  const shift = source ? 3.15 * front + .65 * back : .9 * contact;
  const along = source ? 3.15 * front - .65 * back : -.55 * contact;
  const across = source ? -2.1 * reach - 1.75 * back : .6 * contact;
  const drift = source ? 1.85 * front + 1.3 * back : .54 * contact;
  const sway = source ? p.side.value * reach * .1 : 0;
  b.x += ux * shift - uy * sway;
  b.y += uy * shift + ux * sway;
  b.contentX += ux * drift - uy * sway * .65;
  b.contentY += uy * drift + ux * sway * .65;
  b.w += along * ux * ux + across * uy * uy;
  b.h += along * uy * uy + across * ux * ux;
  b.radius += source ? 4.1 * reach + 3.8 * contact - 1.3 * front : contact;
  if (source) {
    b.roundX += ux * 2.8 * reach;
    b.roundY += uy * 2.8 * reach;
    b.bow += .95 * reach + .4 * abs(front - back);
  }

  if (!adjacent || !reach) return;
  const edge = source ? direction : (direction + 4) % 8;
  if (b.edges.has(edge)) return;
  const neck = p.phase === "joined" ? contact * (1 - smooth(.05, 1, p.strain)) : 0;
  const distance = (TILE + GAP) * (direction % 2 ? SQRT2 : 1);
  const offset = p.side.value;
  b.edges.set(edge, {
    distance: source ? distance - rim(direction) : rim(direction),
    offset: source ? offset : -offset,
    reach, waist: neck * (direction % 2 ? 8 : 10 - .012 * offset * offset),
    bend: contact,
  });
}

function constrain(b: Body) {
  b.x = min(6, max(-6, b.x));
  b.y = min(6, max(-6, b.y));
  b.contentX = min(5, max(-5, b.contentX));
  b.contentY = min(5, max(-5, b.contentY));
  b.w = min(HALF + 8 - abs(b.x), max(HALF - 9, b.w));
  b.h = min(HALF + 8 - abs(b.y), max(HALF - 9, b.h));
  b.radius = min(b.w - 6, b.h - 6, max(20, b.radius));
}

// 只给靠近拉伸点的那个圆角让出空间，另一侧的圆角可以继续保持原来的弧度。
function corners(b: Body) {
  const radii = [b.roundX + b.roundY, -b.roundX + b.roundY,
    -b.roundX - b.roundY, b.roundX - b.roundY].map(change =>
      min(b.w - 4, b.h - 4, b.radius + change));
  b.edges.forEach(({ waist, offset, reach }, i) => {
    if (i % 2) return;
    const v = (offset + b.x * sin(i * PI / 4) - b.y * cos(i * PI / 4)) * reach;
    const room = (i % 4 ? b.w : b.h) - waist - 3;
    const next = i / 2, prev = (next + 3) % 4;
    radii[next] = min(radii[next], room - v);
    radii[prev] = min(radii[prev], room + v);
  });
  return radii;
}

// 顺时针遍历四条边及四个圆角。相邻两张卡共享同一对颈部端点。
// 灰底、缩略图和内容用闭合轮廓裁切，反光在接缝处断开。
function contour(b: Body) {
  const { w, h } = b;
  const radii = corners(b);
  const bow = min(1.4, b.bow);
  // 弯曲的边和圆角共用端点切线。
  const slope = (i: number) => {
    if (b.edges.has(i)) return 0;
    const span = (i % 4 ? w : h) - (radii[i / 2] + radii[(i / 2 + 3) % 4]) / 2;
    return min(.22, 2 * bow / span);
  };
  const cx = HALF + BLEED + b.x, cy = HALF + BLEED + b.y;
  const fmt = (v: number) => round(v * 100) / 100;
  let path = `M${fmt(cx + w)},${fmt(cy - h + radii[3])}`;
  for (let i = 0; i < 8; i++) {
    const ux = cos(i * PI / 4), uy = sin(i * PI / 4);
    const diagonal = i % 2 === 1;
    const r = radii[i >> 1], prev = radii[((i >> 1) + 3) % 4];
    const span = diagonal ? r / SQRT2 : (i % 4 ? w : h) - (prev + r) / 2;
    const base = (w - r) * abs(ux) + (h - r) * abs(uy) + r;
    const cross = diagonal ? (h - w) * Math.sign(ux * uy) / SQRT2 : (prev - r) / 2;
    const point = (u: number, v: number) =>
      `${fmt(cx + ux * u - uy * v)},${fmt(cy + uy * u + ux * v)}`;
    const start = base - (diagonal ? r - span : 0);
    const end = point(start, cross + span);
    const corner = (side: number, k: number) => {
      const tilt = slope((i + side + 8) % 8);
      return point(start + k * (1 - tilt), cross + side * (span - k * (1 + tilt)));
    };
    const contact = b.edges.get(i);
    if (!contact) {
      if (diagonal) {
        const k = span * .55228475;
        path += `C${corner(-1, k)} ${corner(1, k)} ${end}`;
      } else if (bow > .01) {
        const outer = start + 4 * bow / 3;
        path += `C${point(outer, cross - span / 3)} ${point(outer, cross + span / 3)} ${end}`;
      } else path += "L" + end;
      continue;
    }

    const { reach, waist, bend, distance, offset } = contact;
    const tip = base + (distance - b.x * ux - b.y * uy - base) * reach;
    const center = cross + (offset + b.x * uy - b.y * ux - cross) * reach;
    const room = (side: number) => max(0, span - waist - side * (center - cross));
    const shoulder = (side: number) => {
      if (diagonal) return corner(side, span * .2652);
      const tangent = min(span * .55, room(side) * .48);
      return point(start, cross + side * (span - tangent));
    };
    const curve = diagonal ? .63 : distance > rim(i) ? .89 : .73;
    const cut = (tip - start) * curve * bend;
    const thickness = (side: number) => waist + (1 - bend) * (diagonal ? r * .2652 : room(side) * .5);
    const lip = (side: number) => point(tip - cut, center + side * thickness(side));
    // 细丝断开后，沿原来的切线收圆。小圆头随回缩先变饱满，再融回卡面。
    const blend = waist ? 0 : 2 * bend * (1 - bend);
    const cap = min(10, abs(cut) * 1.6, room(1) * .6, room(-1) * .6) * blend;
    const join = (side: number) =>
      point(tip - cut * blend, center + side * (waist + cap + (thickness(side) - cap - waist) * blend));
    path += `C${shoulder(-1)} ${lip(-1)} ${join(-1)}`;
    if (waist) path += "|" + join(1);
    else if (blend) path += `Q${point(tip, center - cap)} ${point(tip, center)}T${join(1)}`;
    path += `C${lip(1)} ${shoulder(1)} ${end}`;
  }
  return path;
}

export const REST = contour(body());

function focusLight(slot: HTMLElement, selector: string, x: number, y: number) {
  const light = slot.querySelector(selector);
  light?.setAttribute("cx", String(BLEED + x));
  light?.setAttribute("cy", String(BLEED + y));
}

// slot 始终是原来的点击区域，动画直接裁切下面的真实卡面。
function draw(slot: HTMLElement, b: Body): Lens {
  constrain(b);
  const path = contour(b);
  slot.style.setProperty("--surface", `path("${path.replaceAll("|", "L")}Z")`);
  const roundness = (b.radius - CORNER) * .0014;
  const scale = (size: number) => 1 + (size < HALF ? .48 : .26) * (size / HALF - 1) - roundness;
  const sx = scale(b.w), sy = scale(b.h);
  slot.style.setProperty("--drift", `translate(${b.contentX}px, ${b.contentY}px) scale(${sx}, ${sy})`);
  // 缩略图沿拉力方向铺到液桥，文字和图标只跟随卡身。
  let width = b.w + b.bow + abs(b.x - b.contentX), height = b.h + b.bow + abs(b.y - b.contentY);
  let tension = 0;
  b.edges.forEach(({ reach, waist, distance, offset }, edge) => {
    const ux = cos(edge * PI / 4), uy = sin(edge * PI / 4);
    const x = distance * ux - offset * uy, y = distance * uy + offset * ux;
    const extentX = abs(x - b.contentX) + waist * abs(uy);
    const extentY = abs(y - b.contentY) + waist * abs(ux);
    width += max(0, extentX - width) * reach;
    height += max(0, extentY - height) * reach;
    if (reach <= tension) return;
    tension = reach;
    focusLight(slot, ".pull-light", HALF + x - ux * 12 * (1 - reach),
      HALF + y - uy * 12 * (1 - reach));
  });
  slot.style.setProperty("--tension", String(tension));
  slot.style.setProperty("--stretch", `scale(${max(1, width / HALF / sx)}, ${max(1, height / HALF / sy)})`);
  const x = HALF - b.w, y = HALF - b.h;
  slot.style.setProperty("--lens", `${y+b.y}px ${x-b.x}px ${y-b.y}px ${x+b.x}px`);
  slot.style.setProperty("--radius", b.radius + "px");
  slot.toggleAttribute("data-pulling", true);
  slot.querySelector(".prism path")?.setAttribute("d", path.replaceAll("|", "M"));
  return { x: HALF + b.x - b.w, y: HALF + b.y - b.h, width: 2 * b.w, height: 2 * b.h, radius: b.radius };
}

function restore(slot: HTMLElement) {
  slot.style.removeProperty("--surface");
  slot.style.removeProperty("--drift");
  slot.style.removeProperty("--stretch");
  slot.style.removeProperty("--tension");
  slot.style.removeProperty("--lens");
  slot.style.removeProperty("--radius");
  slot.removeAttribute("data-pulling");
  slot.querySelector(".prism path")?.setAttribute("d", REST);
}

export function liquidCards(node: HTMLElement, grid: Grid) {
  const pairs: Pair[] = [];
  let active = new Map<HTMLElement, Lens>();
  let frame = 0, last = 0;
  let pointer: {
    slot: HTMLElement; x: number; y: number;
    clientX: number; clientY: number; timeStamp: number; speed: number;
  } | undefined;
  let pending: Pair | undefined;

  function reset() {
    cancelAnimationFrame(frame);
    frame = 0;
    pairs.length = 0;
    pointer = pending = undefined;
    if (active.size) {
      active.forEach((_, slot) => restore(slot));
      active = new Map();
      grid.sync(active);
    }
  }

  function run() {
    if (frame) return;
    last = performance.now();
    frame = requestAnimationFrame(step);
  }

  function step(now: number) {
    const dt = min(.06, max(0, (now - last) / 1000));
    last = now;
    let moving = false;
    const bodies = new Map<HTMLElement, Body>();
    const surface = (slot: HTMLElement) => {
      if (!bodies.has(slot)) bodies.set(slot, body());
      return bodies.get(slot)!;
    };
    for (let i = pairs.length - 1; i >= 0; i--) {
      const pair = pairs[i];
      const alive = advance(pair, dt);
      if (!alive && pair.phase === "free") {
        pairs.splice(i, 1);
        continue;
      }
      moving ||= alive;
      pull(surface(pair.from), pair, true);
      if (pair.contact.value > 0) pull(surface(pair.to), pair, false);
    }
    active.forEach((_, slot) => { if (!bodies.has(slot)) restore(slot); });
    active = new Map();
    bodies.forEach((b, slot) => active.set(slot, draw(slot, b)));
    grid.sync(active);
    frame = moving ? requestAnimationFrame(step) : 0;
  }

  function guide(pair: Pair) {
    if (!pointer) return;
    const angle = pair.direction * PI / 4;
    const cross = pointer.y * cos(angle) - pointer.x * sin(angle);
    const span = pair.direction % 2 ? 6 : 17;
    pair.aim = span * Math.tanh(cross / span);
    pair.speed = max(pair.speed, pointer.speed);
    if (pointer.slot === pair.to) {
      const depth = rim(pair.direction) + pointer.x * cos(angle) + pointer.y * sin(angle);
      pair.depth = smooth(0, TILE, depth);
    }
  }

  function connect(start: number, end: number, reach?: number) {
    const from = node.querySelector<HTMLElement>(`#clip-${grid.ids[start]}`);
    const to = node.querySelector<HTMLElement>(`#clip-${grid.ids[end]}`);
    if (!from || !to) return;
    const dx = end % COLS - start % COLS;
    const dy = Math.floor(end / COLS) - Math.floor(start / COLS);
    const direction = (round(Math.atan2(dy, dx) * 4 / PI) + 8) % 8;
    const adjacent = max(abs(dx), abs(dy)) === 1;
    const tracking = reach !== undefined;
    run();

    // 同一道缝只允许一侧伸出。折返时等对侧收回，滑向第三张时加快收口。
    let retreat: Spring | undefined;
    for (const p of pairs) {
      if (p.to !== from) continue;
      if (p.phase === "free") {
        if (p.from === to) {
          p.leaving = true;
          retreat = p.tip;
        }
        continue;
      }
      if (!tracking) {
        p.leaving = true;
        if (p.phase === "crossing" && (p.from === to || p.tip.value < .25)) p.phase = "free";
      }
      if (p.from === to) return;
    }
    let pair = pairs.find(p => p.from === from && p.to === to);
    if (!pair) {
      pair = {
        from, to, direction, adjacent, phase: "free", reach: 0, aim: 0, depth: .44,
        speed: 0, strain: 0, leaving: false,
        tip: spring(), side: spring(), front: spring(), back: spring(), contact: spring(),
      };
      pairs.push(pair);
    }
    if (!adjacent) {
      pair.front.velocity = 14;
      return;
    }
    if (tracking && pair.phase === "joined") return;
    if (pair.phase === "free") {
      pair.strain = 0;
      pair.retreat = retreat;
    }
    pair.leaving = false;
    pair.reach = reach ?? 1;
    if (pair.phase !== "joined") pair.phase = tracking ? "tracking" : "crossing";
    if (tracking || pointer?.slot === to) guide(pair);
    if (!pair.tip.value && !pair.tip.velocity) pair.side.value = pair.aim;
    return pair;
  }

  function release() {
    if (!pending) return;
    pending.phase = "free";
    pending = undefined;
    run();
  }

  function leave() {
    pointer = undefined;
    release();
  }

  function track(event: PointerEvent) {
    if (!grid.enabled) return;
    const over = (event.target as Element).closest<HTMLElement>(".slot[role=option]");
    const prev = pointer;
    const slot = over ?? prev?.slot;
    if (!slot) return;
    const rect = slot.getBoundingClientRect();
    const scale = TILE / rect.width;
    const { clientX, clientY, timeStamp } = event;
    const x = (clientX - rect.left) * scale - HALF;
    const y = (clientY - rect.top) * scale - HALF;
    const travel = prev ? Math.hypot(clientX - prev.clientX, clientY - prev.clientY) * scale : 0;
    const speed = prev ? min(1, travel / max(8, timeStamp - prev.timeStamp) / 1.6) : 0;
    pointer = { slot, x, y, clientX, clientY, timeStamp, speed };
    if (over) {
      focusLight(slot, ".pointer-light", x + HALF, y + HALF);
      for (const p of pairs) {
        if (p.to === over && (p.phase === "crossing" || p.phase === "joined")) guide(p);
      }
      // 等选中项更新时将预拉的弹簧交给新卡，保留当前速度。
      if (pending?.to === slot || prev?.slot !== slot) return;
    }

    // 指针接近边缘时先带起卡面，穿过间隙时能停在任意伸长度。
    const start = grid.index;
    if (slot.id !== `clip-${grid.ids[start]}`) return release();
    // 靠近圆角横向滑过时仍牵向同一行，只有斜向穿过圆角才连接对角卡片。
    const sx = Math.sign(x), sy = Math.sign(y);
    const cornerCol = start % COLS + sx, corner = start + sx + sy * COLS;
    const acrossCorner = prev && sx * (x - prev.x) > 0 && sy * (y - prev.y) > 0;
    const diagonal = min(abs(x), abs(y)) > HALF - 11 && abs(abs(x) - abs(y)) < 12
      && cornerCol >= 0 && cornerCol < COLS && corner >= 0 && corner < grid.ids.length
      && (acrossCorner || min(abs(x), abs(y)) >= HALF || pending?.to.id === `clip-${grid.ids[corner]}`);
    const dx = diagonal || abs(x) >= abs(y) ? sx : 0;
    const dy = diagonal || abs(y) > abs(x) ? sy : 0;
    const col = start % COLS + dx, end = start + dx + dy * COLS;
    if (col < 0 || col >= COLS || end === start || end < 0 || end >= grid.ids.length) return release();
    const edge = rim(diagonal ? 1 : 0);
    const distance = diagonal ? (abs(x) + abs(y)) / SQRT2 : max(abs(x), abs(y));
    const gap = (TILE + GAP) * (diagonal ? SQRT2 : 1) - edge * 2;
    const progress = (distance - edge) / gap;
    if (distance <= edge - 22 || progress > 1) return release();
    if (pending && pending.to.id !== `clip-${grid.ids[end]}`) release();
    const reach = min(.98, .22 * smooth(edge - 22, edge, distance) + .78 * max(0, progress));
    if (pending) {
      pending.reach = reach;
      guide(pending);
      run();
    } else if (!over || (prev && (x - prev.x) * dx + (y - prev.y) * dy > 0)) {
      pending = connect(start, end, reach);
    }
  }

  node.addEventListener("pointermove", track, true);
  node.addEventListener("pointerleave", leave);
  node.addEventListener("pointercancel", leave);
  return {
    update(next: Grid) {
      const prev = grid;
      grid = next;
      if (!next.enabled || !prev.enabled || prev.ids.length !== next.ids.length
        || prev.ids.some((id, i) => next.ids[i] !== id)) {
        reset();
        return;
      }
      if (prev.index === next.index) return;
      if (pending?.to.id === `clip-${next.ids[next.index]}`) pending = undefined;
      else release();
      connect(prev.index, next.index);
    },
    destroy() {
      node.removeEventListener("pointermove", track, true);
      node.removeEventListener("pointerleave", leave);
      node.removeEventListener("pointercancel", leave);
      reset();
    },
  };
}
