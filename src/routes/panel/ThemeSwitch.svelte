<script lang="ts">
  let { night, toggle }: { night: boolean; toggle: () => void } = $props();

  // 同一块点阵屏，暗点保留月亮背光面的轮廓。
  function pixels(rows: string[], value = "#") {
    return rows.map((row, y) => [...row].map((pixel, x) =>
      pixel === value ? `M${x} ${y}h.84v.84h-.84Z` : "",
    ).join("")).join("");
  }

  const moon = [
    "         #   . ",
    "            .#.",
    "     ##.     . ",
    "   ###... .    ",
    "  #### . . .  #",
    "  ### . . . .  ",
    " ####. . . . . ",
    " #### . . . .  ",
    " ##### . . . . ",
    " ###### . . .  ",
    "  #######..##  ",
    "  ###########  ",
    "   #########   ",
    "     #####     ",
  ];
  const sun = [
    "       #       ",
    "       #       ",
    "  #         #  ",
    "   #  ###  #   ",
    "    #######    ",
    "    #######    ",
    "   #########   ",
    "## ######### ##",
    "   #########   ",
    "    #######    ",
    "    #######    ",
    "   #  ###  #   ",
    "  #         #  ",
    "       #       ",
    "       #       ",
  ];
  const moonLight = pixels(moon);
  const moonShade = pixels(moon, ".");
  const sunlight = pixels(sun);
</script>

<button
  class="theme-toggle"
  class:night
  aria-label="夜间模式"
  aria-pressed={night}
  title={night ? "切换到白天模式" : "切换到夜间模式"}
  onclick={toggle}
>
  <span class="lens" aria-hidden="true">
    <svg viewBox="0 0 15 15" width="17" height="17">
      <g class="moon">
        <path d={moonShade} opacity=".25" />
        <path d={moonLight} />
      </g>
      <path class="sun" d={sunlight} />
    </svg>
  </span>
</button>

<style>
  .theme-toggle {
    --light: #ffad39;
    --beam: #fff9d7;
    --source: 94% 14%;
    --flare: 72% 30%;
    --travel: 30px;
    position: relative;
    flex: none;
    width: 62px;
    height: 32px;
    border: 0;
    border-radius: 11px;
    padding: 0;
    cursor: pointer;
    background: #c2c5c7;
    box-shadow: inset 0 1px 4px #41485552, inset 0 0 0 .5px #373e4833, 0 1px 1px #fff9;
    transition: background-color 250ms, box-shadow 250ms;
  }

  .night {
    --light: #778bff;
    --beam: #e8faff;
    --source: 6% 86%;
    --flare: 28% 70%;
    --travel: 0px;
    background: #090b10;
    box-shadow: inset 0 2px 5px #0009, 0 .5px 1px #ffffff40;
  }

  .theme-toggle:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .lens {
    position: absolute;
    inset: 2px auto 2px 2px;
    width: 28px;
    display: grid;
    place-items: center;
    border-radius: 9px;
    background: radial-gradient(ellipse 90% 100% at var(--source), #fff, transparent 62%), #fff6de;
    box-shadow: inset 0 .75px 1px #fff, inset 0 -1px 2px #d0893945, 0 1px 3px #45290c52;
    transform: translateX(var(--travel));
    transition: transform 340ms cubic-bezier(.2, .86, .23, 1.12), background-color 220ms, box-shadow 220ms;
  }

  .night .lens {
    background: radial-gradient(ellipse 90% 100% at var(--source), #c3d7ff, #576fb269 39%, transparent 80%), #303441;
    box-shadow: inset .5px .75px 1px #ffffff70, inset 0 -2px 5px #8496ff55, 0 1px 4px #0009;
  }

  /* 只在受光的圆角留一道亮弧，光晕沿槽壁扩散。 */
  .lens::before {
    content: "";
    position: absolute;
    inset: -15px;
    z-index: -1;
    pointer-events: none;
    background: radial-gradient(ellipse 15px 17px at var(--flare), var(--light), transparent);
    opacity: .62;
  }

  .lens::after {
    content: "";
    position: absolute;
    inset: -1.5px;
    border-radius: 10.5px;
    border: 1px solid var(--beam);
    box-shadow: inset 0 0 3px 1px var(--light);
    -webkit-mask-image: radial-gradient(ellipse 76% 82% at var(--source), #000 36%, transparent 85%);
    mask-image: radial-gradient(ellipse 76% 82% at var(--source), #000 36%, transparent 85%);
  }

  .theme-toggle:hover .lens { filter: brightness(1.08); }
  .theme-toggle:active .lens { transform: translateX(var(--travel)) scale(.92); transition-duration: 75ms; }
  svg { overflow: visible; }
  .moon, .sun { transition: opacity 180ms; }
  .moon { fill: #fff; opacity: 0; filter: drop-shadow(0 0 1.2px #fff7); }
  .sun { fill: #ad5409; filter: drop-shadow(0 0 1px #ffb43799); }
  .night .moon { opacity: 1; }
  .night .sun { opacity: 0; }

  @media (prefers-reduced-motion: reduce) {
    .theme-toggle, .lens, .moon, .sun { transition: none; }
    .theme-toggle:active .lens { transform: translateX(var(--travel)); }
  }
</style>
