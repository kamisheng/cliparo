import assert from "node:assert/strict";
import test from "node:test";
import { panelLayout, previewPosition } from "../src/routes/panel/geometry.js";

for (const [width, height] of [[1920, 1080], [1280, 720], [800, 600], [640, 480], [512, 384]]) {
  test(`${width}×${height} keeps every preview on screen and clear of the controls`, () => {
    for (const x of [-10, width / 2, width]) {
      for (const y of [-10, height / 2, height]) {
        const frame = panelLayout(width, height, x, y);
        const { scale, preview } = frame;
        assert.ok(preview <= 200 && preview > 100);
        for (let i = 0; i < 10; i++) {
          const { left, top, origin } = previewPosition(i, preview);
          assert.ok(origin > 0 && origin < preview);
          assert.equal(left + origin, 68 + 114 * (i % 5));
          assert.ok(frame.x + left * scale >= 0);
          assert.ok(frame.x + (left + preview) * scale <= width);
          assert.ok(frame.y + top * scale >= 0);
          assert.ok(frame.y + (top + preview) * scale <= height);
          assert.ok(i < 5 ? top + preview < 152 : top > 430);
        }
      }
    }
  });
}

test("desktop anchors are preserved when there is room", () => {
  assert.deepEqual(panelLayout(1440, 900, 275, 145), { x: 275, y: 145, scale: 1, preview: 200 });
});

test("previews avoid the taskbar, Dock and menu bar", () => {
  for (const area of [[0, 0, 800, 552], [64, 24, 736, 576], [0, 36, 800, 498]]) {
    const [x, y, w, h] = area;
    for (const anchor of [0, 800]) {
      const frame = panelLayout(800, 600, anchor, anchor, area);
      for (const i of [0, 4, 5, 9]) {
        const { left, top } = previewPosition(i, frame.preview);
        assert.ok(frame.x + left * frame.scale >= x);
        assert.ok(frame.y + top * frame.scale >= y);
        assert.ok(frame.x + (left + frame.preview) * frame.scale <= x + w);
        assert.ok(frame.y + (top + frame.preview) * frame.scale <= y + h);
      }
    }
  }
});
