"""Run after npm run build with Python Playwright and Chromium available."""

from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

BUILD = Path(__file__).resolve().parents[1] / "build"

# 模拟窗口和 IPC，测试不会接触系统剪贴板或真实数据库。
FIXTURE = r"""
const callbacks = [];
window.updates = { current: null, requests: [] };
window.listeners = {};
window.audit = { selected: 0, pastes: [], releases: [], layouts: [], hidden: 0, queries: [], texts: [], images: 0 };
window.fire = (name, payload = {}) => callbacks[listeners["clip://" + name]]({payload});
const records = window.records = [
  "今天的会议纪要。".repeat(70), "Spring motion study", "Image",
  "C:\\Design\\Brief.pdf", "let theme = .glass", "春日", "test",
  "京都・散歩", "/tmp/Report.xlsx", "10:30 Design sync",
].map((text, i) => ({
  id: i + 1, text, preview: text.slice(0, 160), pinned: i === 0,
  kind: ["text","text","image","files","text","text","text","text","files","text"][i],
  createdAt: Date.now() - i * i * 65000,
}));
window.__TAURI_INTERNALS__ = {
  transformCallback(fn) { return callbacks.push(fn) - 1 },
  async invoke(cmd, args) {
    switch (cmd) {
      case "plugin:event|listen": listeners[args.event] = args.handler; return args.handler;
      case "get_update_status": return updates.current;
      case "install_update":
        updates.requests.push(args.version);
        return;
      case "get_items": {
        audit.queries.push(args.query);
        const found = records.filter(x => x.text.includes(args.query)).slice(0, args.limit);
        if (args.query === "delayed") await new Promise(resolve => window.finishQuery = resolve);
        return found.map(x => ({ ...x, text: x.text.length > 300 ? null : x.text }));
      }
      case "get_item_text": audit.texts.push(args.itemId); return records.find(x => x.id === args.itemId).text;
      case "get_item_image": audit.images++; return "/favicon.png";
      case "get_file_icon": return null;
      case "sync_panel_glass": audit.layouts.push(args.panes); return args.panes.length ? window.surface : "plain";
      case "set_selection": audit.selected = args.itemId; audit.card = args.card; break;
      case "paste_item": audit.pastes.push(args.itemId); break;
      case "hide_panel": audit.hidden++; break;
      case "pin_item": records.find(x => x.id === args.itemId).pinned = args.pinned; break;
      case "disarm_release": audit.disarmed = true; break;
      case "release_panel_key": audit.releases.push(args); break;
      case "delete_item": {
        const index = records.findIndex(x => x.id === args.itemId);
        if (index < 0) throw Error("missing item");
        records.splice(index, 1);
        break;
      }
      case "get_file_image":
        window.pendingPreviews ??= new Map();
        return new Promise(resolve => pendingPreviews.set(args.path, resolve));
      case "reveal_panel": audit.disarmed = false; break;
      default: throw Error(cmd);
    }
  }
};
"""


def local_asset(route):
    path = urlsplit(route.request.url).path
    file = BUILD / ("index.html" if path == "/panel" else path.lstrip("/"))
    if file.is_file() and file.resolve().is_relative_to(BUILD.resolve()):
        route.fulfill(path=file)
    else:
        route.abort()


def check_pointer(page, options, windows):
    assert page.evaluate("audit.card === null")
    first = options.first
    first.hover()
    page.wait_for_function("audit.card && audit.selected === 1")
    card = page.evaluate("audit.card")
    assert card["viewportWidth"] == page.viewport_size["width"]
    assert abs(first.bounding_box()["width"] - card["size"]) < .5
    page.mouse.wheel(0, 120)
    expect(options.nth(1)).to_have_attribute("aria-selected", "true")
    page.mouse.move(card["x"] + 15, card["y"] + 25)
    expect(page.locator(".preview")).to_contain_text("Spring")
    assert page.evaluate("audit.selected") == 2 and page.evaluate("audit.card") == card
    page.mouse.wheel(-120, 0)
    expect(first).to_have_attribute("aria-selected", "true")
    expect(page.locator(".preview")).to_contain_text("今天")
    # 预览延时消失，卡片之间的间隙立即取消松手粘贴。
    gap = (card["x"] + card["size"] + options.nth(1).bounding_box()["x"]) / 2
    page.mouse.move(gap, card["y"] + card["size"] / 2)
    assert page.evaluate("audit.card === null")
    expect(page.locator(".preview")).to_be_visible()
    # 手指离开触控板后，WebKit 可能把惯性事件继续发往原卡片。
    first.dispatch_event("wheel", {"deltaY": 120, "clientX": 1, "clientY": 1})
    assert page.evaluate("audit.card === null && audit.selected === 1")
    first.hover()
    assert page.evaluate("audit.card") == card
    page.locator(".preview-text").hover()
    page.mouse.wheel(0, 120)
    page.wait_for_function("document.querySelector('.preview-text')?.scrollTop > 0")
    assert page.evaluate("audit.card === null && audit.selected === 1")
    page.mouse.move(1, 1)
    expect(page.locator(".preview")).to_have_count(0)
    options.last.hover()
    page.mouse.wheel(0, 120)
    expect(page.locator(".preview")).to_contain_text("10:30")
    assert page.evaluate("audit.selected") == 10
    first.hover()
    # 按住快捷键时，按行滚动的鼠标也可能将滚轮事件送到横轴。
    wheel = {"clientX": card["x"] + card["size"] / 2, "clientY": card["y"] + card["size"] / 2,
             "deltaMode": 1, "shiftKey": True, "metaKey": not windows, "ctrlKey": windows}
    for delta, expected in [(3, 2), (3, 3), (-3, 2), (-3, 1), (-3, 1)]:
        first.dispatch_event("wheel", {**wheel, "deltaX": delta})
        assert page.evaluate("audit.selected") == expected and page.evaluate("audit.card") == card
    if windows:
        # Ctrl+滚轮不能放大面板。按着触发键时数字上排传入的是 !、@ 等符号。
        blocked = first.evaluate("""(el, init) => !el.dispatchEvent(new WheelEvent(
            'wheel', {...init, deltaY: 3, bubbles: true, cancelable: true}
        ))""", wheel)
        assert blocked and page.evaluate("audit.selected === 2") and page.evaluate("audit.card") == card
        page.keyboard.press("Control+Shift+Digit1")
        assert page.evaluate("audit.selected === 1") and page.evaluate("audit.card") == card
        page.mouse.move(1, 1)
        first.hover()
        preview = page.locator(".preview-text")
        expect(preview).to_be_visible()
        preview.dispatch_event("wheel", {"deltaX": 120, "ctrlKey": True, "shiftKey": True})
        assert preview.evaluate("el => el.scrollTop") > 0 and page.evaluate("audit.selected === 1")
    page.mouse.move(1, 1)
    assert page.evaluate("audit.card === null && audit.selected === 1")


def check_pointer_pull(page, options, motion):
    first, second = options.first, options.nth(1)
    first.hover()
    bounds, target = first.bounding_box(), second.bounding_box()
    edge = bounds["x"] + bounds["width"]
    y = bounds["y"] + bounds["height"] / 2
    path = first.locator(".prism path")
    active = page.locator("[data-pulling]")
    page.mouse.move(edge + 3, y - 20)
    assert page.evaluate("audit.card === null && audit.selected === 1")
    if motion == "reduce":
        expect(active).to_have_count(0)
    else:
        # 停在间隙内时只有原卡跟随鼠标，原生玻璃和点击区域也保持分离。
        expect(active).to_have_count(1)
        page.wait_for_function("document.querySelector('.prism path').getBBox().width > 106")
        near = path.evaluate("p => p.getBBox().width")
        assert near < 109
        page.mouse.move(target["x"] - 2, y - 20)
        page.wait_for_function("document.querySelector('.prism path').getBBox().width > 111")
        assert path.evaluate("p => p.getBBox().width") > near + 2
        assert not second.evaluate("el => el.hasAttribute('data-pulling')")
        assert page.evaluate("audit.card === null && audit.layouts.at(-1)[2].width === 104")
        assert first.bounding_box() == bounds and second.bounding_box() == target

        # 未碰到下一张就原路返回，不应触发粘连或换选。
        first.hover()
        expect(active).to_have_count(0)
        assert page.evaluate("audit.selected === 1 && !!audit.card")
        page.mouse.move(edge + 6, y + 20)
        expect(active).to_have_count(1)
        page.mouse.move(target["x"] + 9, y + 20)
        page.wait_for_function("""() => {
            const slots = document.querySelectorAll('.slot');
            const path = slots[0].querySelector('.prism path');
            const bbox = path.getBBox();
            const bleed = path.ownerSVGElement.viewBox.baseVal.x;
            const seam = path.getAttribute('d').split('M')[2];
            return seam && +seam.split(',')[1].split('C')[0] > bleed + 57
                && Math.abs(bbox.x + bbox.width - bleed - 114) < .1;
        }""")
        assert page.evaluate("audit.selected === 2 && !!audit.card")
        first.hover()
        expect(active).to_have_count(0)
        assert page.evaluate("audit.selected === 1 && !!audit.card")
    page.mouse.move(1, 1)
    expect(page.locator(".preview")).to_have_count(0)


def check_spring_response(page, options):
    first = options.first
    first.hover()
    rect = first.bounding_box()
    path = first.locator(".prism path")

    def move(x):
        page.mouse.move(rect["x"] + x, rect["y"] + rect["height"] / 2)

    def tip():
        return path.evaluate("""p => {
            const b = p.getBBox();
            return b.x + b.width - p.ownerSVGElement.viewBox.baseVal.x;
        }""")

    page.clock.install()
    page.clock.pause_at(page.evaluate("Date.now() / 1000 + 1"))
    # 靠近边缘就有预拉。停在缝里时只有原卡伸长，稳定后无需继续同步玻璃。
    move(97)
    page.clock.run_for(160)
    assert 104 < tip() < 109 and page.evaluate("audit.selected === 1 && !!audit.card")
    move(109)
    page.clock.run_for(850)
    held = tip()
    updates = page.evaluate("audit.layouts.length")
    page.clock.run_for(180)
    assert 109 < held < 114 and tip() == held
    assert page.evaluate("audit.layouts.length") == updates
    assert page.evaluate("!audit.card && audit.layouts.at(-1)[2].width === 104")

    # 中途折返，前缘从当前位置回收，不能瞬移、换选或粘住第二张。
    move(52)
    page.clock.run_for(32)
    assert 104 < tip() < held and not options.nth(1).evaluate("e => e.hasAttribute('data-pulling')")
    page.clock.run_for(1000)
    assert tip() == 104 and page.evaluate("audit.selected === 1 && !!audit.card")

    # 同一时刻，刚进下一张的指针仍牵着原卡，深入卡片的指针已经拉断连接。
    for x, joined in [(120, True), (202, False)]:
        move(x)
        page.clock.run_for(32)
        drift = first.locator(".face").evaluate("e => new DOMMatrix(getComputedStyle(e).transform).m41")
        assert tip() > 105 and abs(drift) < 1
        page.clock.run_for(144)
        assert path.get_attribute("d").count("M") == 2
        page.clock.run_for(288)
        assert (path.get_attribute("d").count("M") == 2) == joined
        if joined:
            # 刚断开就折返。旧卡先回收，不能和新卡同时往缝里伸。
            for _ in range(24):
                page.clock.run_for(16)
                if path.get_attribute("d").count("M") == 1:
                    break
            move(109)
            for _ in range(16):
                page.clock.run_for(16)
                other = options.nth(1).locator(".prism path").evaluate(
                    "p => p.ownerSVGElement.viewBox.baseVal.x - p.getBBox().x")
                assert min(tip() - 104, other) < 1
            assert other > 4 and page.evaluate("!audit.card && audit.selected === 2")
        move(52)
        page.clock.run_for(1600)
        assert not page.locator("[data-pulling]").count()
    page.clock.resume()
    page.mouse.move(1, 1)
    expect(page.locator(".preview")).to_have_count(0)


def check_pull(page, options, motion):
    expect(page.locator(".selection")).to_have_count(0)
    first = options.first
    lip = first.locator(".lip")
    assert lip.evaluate("el => parseFloat(getComputedStyle(el).strokeWidth)") <= 2
    assert lip.evaluate("el => getComputedStyle(el).stroke") != "none"
    page.wait_for_function("!document.getAnimations().some(a => a.playState === 'running')")
    bounds = first.bounding_box()
    first.evaluate("""slot => {
        const path = slot.querySelector('.prism path');
        const tiles = [...document.querySelectorAll('.slot .tile')].slice(0, 2);
        window.framesSeen = [];
        window.probe = new MutationObserver(() => {
            const lens = audit.layouts.at(-1)[1];
            const rect = slot.getBoundingClientRect();
            framesSeen.push({
                count: document.querySelectorAll('[data-pulling] .tile').length,
                clipped: tiles.every(t => getComputedStyle(t).clipPath.startsWith('path(')),
                moved: tiles.every(t => getComputedStyle(t.querySelector('.face')).transform !== 'none'),
                joined: path.getAttribute('d').split('M').length === 3,
                tip: path.getBBox().x + path.getBBox().width - path.ownerSVGElement.viewBox.baseVal.x,
                targetShift: new DOMMatrix(getComputedStyle(tiles[1].querySelector('.face')).transform).m41,
                x: rect.x, width: rect.width, lens: lens.width, radius: lens.radius,
            });
        });
        probe.observe(path, {attributes: true, attributeFilter: ['d']});
    }""")
    page.keyboard.press("ArrowRight")
    expect(options.nth(1)).to_have_attribute("aria-selected", "true")
    if motion == "no-preference":
        page.wait_for_function("framesSeen.length && !document.querySelector('[data-pulling]')")
    frames = page.evaluate("() => { probe.disconnect(); return framesSeen; }")
    if motion == "no-preference":
        joined = [i for i, f in enumerate(frames) if f["joined"]]
        assert joined and all(frames[i]["count"] == 2 and frames[i]["clipped"]
                              and frames[i]["moved"] for i in joined)
        assert any(f["count"] == 1 and 104 < f["tip"] < 114 and f["targetShift"] == 0
                   for f in frames[:joined[0]])
        assert all(abs(frames[i]["tip"] - 114) < .1 and frames[i]["targetShift"] >= 0 for i in joined)
        assert any(f["lens"] > 108 for f in frames)
        assert any(f["lens"] < 99 and f["radius"] > 31 for f in frames)
        assert any(f["count"] == 2 and not f["joined"] and f["lens"] > 105
                   for f in frames[joined[-1] + 1:])
        assert all(f["x"] == bounds["x"] and f["width"] == bounds["width"] for f in frames)
    else:
        assert not frames
    assert first.locator(".prism path").evaluate("p => p.getBBox().width") == 104
    assert first.bounding_box() == bounds
    expect(page.locator('.slot[style*="--surface"]')).to_have_count(0)
    page.wait_for_function("width => Math.abs(audit.layouts.at(-1)[1].width - width) < .01",
                           arg=bounds["width"])
    page.keyboard.press("ArrowLeft")
    if motion == "no-preference":
        # 在两张卡片粘连时开启减少动态效果，原生玻璃和卡面应一起复位。
        page.wait_for_function("document.querySelector('.prism path').getAttribute('d').split('M').length === 3")
        page.emulate_media(reduced_motion="reduce")
        expect(page.locator("[data-pulling]")).to_have_count(0)
        page.wait_for_function("audit.layouts.at(-1).slice(1).every(p => p.width === 104 && p.radius === 25)")
        page.emulate_media(reduced_motion=motion)


def check_update(page):
    button = page.locator(".update")
    search = page.get_by_role("combobox")
    expect(button).to_have_count(0)
    before = page.evaluate("audit.pastes.length")
    page.evaluate("""() => {
        window.statusUpdate = (phase, percent = null) => {
            updates.current = phase ? { version: "1.2.3", phase, percent } : null;
            fire('update-status', updates.current);
        };
        statusUpdate('available');
    }""")
    expect(button).to_have_accessible_name("更新至 1.2.3 并重启")
    expect(button).to_have_text("更新 1.2.3")
    assert page.evaluate("!updates.requests.length")
    assert search.bounding_box()["width"] > 100
    assert page.locator(".toolbar").evaluate("bar => bar.scrollWidth <= bar.clientWidth")
    button.click()
    expect(button).to_be_disabled()
    page.evaluate("statusUpdate('downloading', 42)")
    expect(button).to_have_text("下载 42%")
    page.evaluate("document.querySelector('.update').click()")
    assert page.evaluate("updates.requests") == ["1.2.3"]
    page.evaluate("() => { fire('hide-panel'); statusUpdate('failed'); fire('show-panel'); }")
    expect(search).to_be_focused()
    expect(button).to_have_text("重试更新")
    expect(button).to_be_enabled()
    button.press("Enter")
    expect(button).to_be_disabled()
    assert page.evaluate("updates.requests") == ["1.2.3", "1.2.3"]
    page.evaluate("statusUpdate('installing')")
    expect(button).to_have_text("正在安装")
    page.evaluate("statusUpdate(null)")
    expect(button).to_have_count(0)
    assert page.evaluate("audit.pastes.length") == before


def check_search(page):
    search = page.get_by_role("combobox")
    options = page.get_by_role("option")
    page.evaluate("fire('show-panel')")
    expect(search).to_be_focused()
    # 同一轮事件内直接确认，不能粘贴上一轮的第一条。
    search.evaluate("""el => {
        el.value = 'Brief';
        el.dispatchEvent(new InputEvent('input', { bubbles: true }));
        el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    }""")
    page.wait_for_function("audit.pastes.at(-1) === 4")
    before = page.evaluate("audit.pastes.length")
    page.evaluate("fire('show-panel')")
    expect(search).to_be_focused()
    options.first.hover()
    page.wait_for_function("audit.card !== null")
    search.fill("delayed")
    page.wait_for_function("window.finishQuery !== undefined")
    assert page.evaluate("!audit.card && !audit.selected")
    search.press("Enter")
    search.fill("Spring")
    page.evaluate("finishQuery()")
    expect(options).to_have_count(1)
    expect(options.locator("mark")).to_have_text("Spring")
    assert page.evaluate("audit.pastes.length") == before
    search.dispatch_event("compositionstart")
    search.fill("会议")
    search.press("Enter")
    page.wait_for_timeout(130)
    assert page.evaluate("audit.queries.at(-1)") == "Spring"
    search.dispatch_event("compositionend")
    expect(options.first.locator("mark").first).to_have_text("会议")
    options.first.hover()
    expect(page.locator(".preview-text")).to_contain_text("今天的会议纪要。" * 70)
    assert page.evaluate("audit.texts.at(-1)") == 1
    search.fill(".pdf")
    expect(options.first).to_have_accessible_name("Brief.pdf")
    expect(options.locator("mark")).to_have_text(".pdf")
    search.fill("nothing-here")
    search.press("Enter")
    expect(options).to_have_count(0)
    assert page.evaluate("audit.pastes.length") == before
    page.evaluate("window.finishQuery = undefined")
    search.fill("delayed")
    page.wait_for_function("window.finishQuery !== undefined")
    search.press("Enter")
    search.press("Escape")
    page.evaluate("finishQuery(); fire('items-updated')")
    expect(options).to_have_count(0)
    assert page.evaluate("audit.pastes.length") == before
    assert page.evaluate("audit.queries.at(-1)") == "delayed"


def check_panel(browser, width, height, theme, motion, surface="plain", platform="MacIntel"):
    windows = platform == "Win32"
    liquid = surface == "glass" or windows
    page = browser.new_page(viewport={"width": width, "height": height},
                            color_scheme=theme, reduced_motion=motion,
                            device_scale_factor=1.5 if windows else 1)
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.route("**/*", local_asset)
    page.add_init_script(f"window.surface = '{surface}';" + FIXTURE)
    page.add_init_script(f"Object.defineProperty(navigator, 'platform', {{get: () => '{platform}'}})")
    page.goto("https://cliparo.test/panel")
    page.wait_for_function("listeners['clip://file-progress'] !== undefined")
    page.evaluate("for (let i = 0; i < 8; i++) fire('items-updated')")
    assert page.evaluate("!audit.queries.length && !audit.images && !audit.texts.length")
    page.evaluate("fire('show-panel', {stageX: 140, stageY: 75})")
    search = page.get_by_role("combobox")
    options = page.get_by_role("option")
    expect(search).to_be_focused()
    expect(options).to_have_count(10)
    expect(options.nth(3)).to_have_accessible_name("Brief.pdf")
    assert page.evaluate("audit.queries.length === 1 && !audit.texts.length")
    page.wait_for_function("audit.layouts.at(-1)?.length === 11")
    if liquid:
        expect(page.locator(".panel")).to_have_attribute("data-material", surface)
        page.wait_for_function("""() => {
            const card = audit.layouts.at(-1)[1];
            return Math.abs(card.radius - card.width * 25 / 104) < .01;
        }""")
        tile = options.nth(1).locator(".tile")
        tint = "rgba(21, 25, 34, 0.72)" if theme == "dark" else "rgba(242, 245, 248, 0.68)"
        if surface == "plain":
            tint = "rgb(21, 25, 34)" if theme == "dark" else "rgb(242, 245, 248)"
        expect(tile).to_have_css("background-color", tint)
        expect(tile).to_have_css("background-image", "none")
        check_pull(page, options, motion)
        check_pointer_pull(page, options, motion)
        if motion == "no-preference":
            check_spring_response(page, options)
    check_pointer(page, options, windows)
    for key, expected in [("ArrowRight", 2), ("ArrowDown", 7), ("0", 10), ("1", 1)]:
        page.keyboard.press(key)
        assert page.evaluate("audit.selected") == expected
        expect(options.nth(expected - 1)).to_have_attribute("aria-selected", "true")
    page.keyboard.press("Control+Shift+v")
    expect(search).to_have_value("")
    page.keyboard.press("Enter")
    assert page.evaluate("audit.pastes") == [1]

    page.evaluate("fire('show-panel', {stageX: 140, stageY: 75})")
    expect(search).to_be_focused()
    for index, text in [(0, "今天"), (4, "let"), (5, "春日"), (9, "10:30")]:
        options.nth(index).hover()
        page.wait_for_function("n => audit.selected === n", arg=index + 1)
        expect(page.locator(".preview")).to_contain_text(text)
        rect = page.locator(".preview-slot").bounding_box()
        assert rect["x"] >= 0 and rect["x"] + rect["width"] <= width
        assert rect["y"] >= 0 and rect["y"] + rect["height"] <= height
        if motion == "reduce":
            assert page.evaluate("document.getAnimations().length") == 0
    page.wait_for_function("audit.layouts.at(-1).length === 12")
    pin = options.nth(9).get_by_role("button")
    pin.click()
    expect(pin).to_have_attribute("aria-pressed", "true")
    pin.press("Enter")
    expect(pin).to_have_attribute("aria-pressed", "false")
    assert page.evaluate("audit.pastes") == [1]
    page.mouse.move(1, 1)
    search.fill("Brief")
    expect(options).to_have_count(1)
    expect(page.locator(".preview")).to_have_count(0)
    page.wait_for_function("audit.layouts.at(-1).length === 2")
    search.fill("no-such-item")
    expect(page.get_by_role("status")).to_be_visible()
    page.get_by_role("button", name="清空搜索").click()
    expect(options).to_have_count(10)
    options.nth(2).click()
    assert page.evaluate("audit.pastes") == [1, 3]
    page.evaluate("fire('show-panel', {triggerId: 42, stageX: 140, stageY: 75})")
    expect(search).to_be_focused()
    expect(options.first).to_have_attribute("aria-selected", "true")
    if windows:
        page.keyboard.down("Shift")
        page.keyboard.down("v")
        page.keyboard.down("v")
        expect(search).to_have_value("")
        page.keyboard.press("Digit3")
        assert page.evaluate("audit.selected") == 3
        page.keyboard.up("Shift")
        assert page.evaluate("audit.releases") == []
        page.keyboard.up("v")
        assert page.evaluate("audit.releases") == [{"generation": 42, "control": False}]
        page.keyboard.press("v")
        expect(search).to_have_value("v")
        page.evaluate("fire('show-panel', {triggerId: 43, stageX: 140, stageY: 75})")
        expect(search).to_be_focused()
        page.keyboard.press("Control")
        page.keyboard.press("v")
        assert page.evaluate("audit.releases") == [
            {"generation": 42, "control": False}, {"generation": 43, "control": True}
        ]
    page.keyboard.press("Escape")
    assert page.evaluate("audit.hidden") == 1
    page.evaluate("fire('show-panel')")
    expect(search).to_be_focused()
    expect(search).to_have_value("")
    expect(options.first).to_have_attribute("aria-selected", "true")
    for key in ["ArrowRight", "ArrowDown", "ArrowLeft", "0", "ArrowUp"]:
        page.keyboard.press(key)
    assert page.evaluate("audit.selected") == 5
    if liquid:
        page.wait_for_function("!document.querySelector('[data-pulling]')")
        expect(page.locator('.slot[style*="--surface"]')).to_have_count(0)
    page.wait_for_function("!document.getAnimations().some(a => a.playState === 'running')")
    ring = page.locator(".selected .prism" if liquid else ".selection").bounding_box()
    target = options.nth(4).bounding_box()
    for axis in ["x", "y", "width", "height"]:
        assert abs(ring[axis] - target[axis]) < 0.5, (axis, ring, target)
    page.emulate_media(forced_colors="active")
    page.wait_for_function("audit.layouts.at(-1).length === 0")
    expect(page.locator(".selection")).to_be_hidden()
    expect(options.nth(4).locator(".tile")).to_have_css("outline-style", "solid")
    page.emulate_media(forced_colors="none")
    page.wait_for_function("audit.layouts.at(-1).length === 11")
    page.get_by_role("button", name="关闭面板").click()
    assert page.evaluate("audit.hidden") == 2
    toggle = page.get_by_role("button", name="夜间模式")
    expect(toggle).to_have_attribute("aria-pressed", str(theme == "dark").lower())
    page.evaluate("fire('show-panel')")
    search.fill("Brief")
    expect(options).to_have_count(1)
    surfaces = page.locator(".toolbar, .tile")
    colors = "els => els.map(e => getComputedStyle(e).backgroundColor)"
    before = surfaces.evaluate_all(colors)
    lens = toggle.locator(".lens")
    start = lens.bounding_box()["x"]
    toggle.click()
    expect(toggle).to_have_attribute("aria-pressed", str(theme == "light").lower())
    page.evaluate("Promise.all(document.getAnimations().map(a => a.finished))")
    after = surfaces.evaluate_all(colors)
    assert len(before) == len(after) == 2 and all(a != b for a, b in zip(before, after))
    moved = lens.bounding_box()["x"] - start
    assert moved > 15 if theme == "dark" else moved < -15
    expect(search).to_be_focused()
    expect(search).to_have_value("Brief")
    assert page.evaluate("audit.pastes") == [1, 3]
    check_update(page)
    if width == 1280:
        page.get_by_role("button", name="关闭面板").click()
        check_search(page)
    page.evaluate("""() => {
        for (const index of [2, 3, 4, 5]) {
            Object.assign(records[index], {kind: 'files', text: '/tmp/' + index + '.png'});
        }
        fire('show-panel');
    }""")
    expect(search).to_be_focused()
    page.wait_for_function("window.pendingPreviews?.size === 2")
    page.keyboard.press("6")
    assert page.evaluate("Array.from(pendingPreviews.keys())") == ["/tmp/2.png", "/tmp/3.png"]
    page.evaluate("pendingPreviews.get('/tmp/2.png')(null)")
    page.wait_for_function("pendingPreviews.has('/tmp/5.png')")
    assert not page.evaluate("pendingPreviews.has('/tmp/4.png')")
    before = page.evaluate("audit.pastes.length")
    options.first.click()
    assert page.evaluate("audit.pastes.length") == before + 1
    page.evaluate("pendingPreviews.forEach(finish => finish(null)); fire('show-panel')")
    expect(search).to_be_focused()
    options.nth(1).click(button="right")
    remove = page.get_by_role("button", name="从历史移除")
    expect(remove).to_be_focused()
    assert page.evaluate("audit.disarmed && audit.card === null")
    remove.click()
    expect(options).to_have_count(9)
    expect(options.nth(1)).to_have_attribute("id", "clip-3")
    expect(options.nth(1)).to_have_attribute("aria-selected", "true")
    assert page.evaluate("audit.disarmed && audit.card === null")
    assert page.evaluate("audit.pastes.length") == before + 1
    page.reload()
    expect(toggle).to_have_attribute("aria-pressed", str(theme == "light").lower())
    toggle.press("Space")
    expect(toggle).to_have_attribute("aria-pressed", str(theme == "dark").lower())
    assert not errors, errors
    page.close()
    print(f"OK {platform} {surface} {width}x{height} {theme} {motion}")


if __name__ == "__main__":
    with sync_playwright() as playwright:
        chromium = playwright.chromium.launch()
        for case in [(1280, 800, "dark", "no-preference"), (800, 600, "light", "no-preference"),
                     (640, 480, "dark", "reduce"), (512, 384, "light", "reduce"),
                     (1280, 800, "dark", "no-preference", "glass"),
                     (800, 600, "light", "no-preference", "glass"),
                     (800, 600, "light", "reduce", "glass"),
                     (1280, 800, "dark", "no-preference", "blur", "Win32"),
                     (800, 600, "light", "no-preference", "blur", "Win32"),
                     (800, 600, "light", "reduce", "blur", "Win32"),
                     (640, 480, "dark", "reduce", "plain", "Win32")]:
            check_panel(chromium, *case)
        chromium.close()
