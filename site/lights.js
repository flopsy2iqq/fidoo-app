// The keyboard on the home page. The frames in lights.png come from the light engine of the firmware:
// a pixel is a key, a row a frame, and the modes stand one below the other in the order of the buttons.
"use strict";
(() => {
  const FRAMES = 160, STEP = 62, KEYS = 61;
  const rows = [
    "Esc 1 2 3 4 5 6 7 8 9 0 - = Backspace:2",
    "Tab:1.5 Q W E R T Y U I O P [ ] \\:1.5",
    "Caps:1.75 A S D F G H J K L ; ' Enter:2.25",
    "Shift:2.25 Z X C V B N M , . / Shift:2.75",
    "Ctrl:1.25 Win:1.25 Alt:1.25 Space:6.25 Alt:1.25 Menu:1.25 Ctrl:1.25 Fn:1.25",
  ];
  const board = document.querySelector(".board");
  const buttons = [...document.querySelectorAll(".modes button")];
  const keys = [];
  board.textContent = "";
  rows.forEach((row, y) => {
    let x = 0;
    for (const key of row.split(" ")) {
      const [name, width = "1"] = key.split(":");
      const cap = document.createElement("b");
      cap.textContent = name;
      cap.classList.toggle("long", name.length > 1);
      cap.style.setProperty("--x", x);
      cap.style.setProperty("--y", y);
      cap.style.setProperty("--w", width);
      board.append(cap);
      keys.push(cap);
      x += +width;
    }
  });

  const still = matchMedia("(prefers-reduced-motion: reduce)");
  let light, mode = 0, start = 0, seen = true, last = 0;

  // Between two frames the colours are mixed.
  const draw = (time) => {
    const at = still.matches ? 40 : (time - start) / STEP % FRAMES;
    const now = Math.floor(at), part = at - now;
    const a = (mode * FRAMES + now) * KEYS * 4, b = (mode * FRAMES + (now + 1) % FRAMES) * KEYS * 4;
    keys.forEach((key, i) => {
      const mix = (c) => Math.round(light[a + i * 4 + c] * (1 - part) + light[b + i * 4 + c] * part);
      key.style.setProperty("--c", `${mix(0)} ${mix(1)} ${mix(2)}`);
    });
  };
  const tick = (time) => {
    if (!seen || still.matches) return;
    if (time - last > 30) {
      last = time;
      draw(time);
    }
    requestAnimationFrame(tick);
  };

  const picture = new Image();
  picture.onload = () => {
    const canvas = document.createElement("canvas");
    canvas.width = picture.width;
    canvas.height = picture.height;
    const pen = canvas.getContext("2d", { willReadFrequently: true });
    pen.drawImage(picture, 0, 0);
    light = pen.getImageData(0, 0, picture.width, picture.height).data;
    start = performance.now();
    draw(start);
    requestAnimationFrame(tick);
    new IntersectionObserver(([entry]) => {
      const before = seen;
      seen = entry.isIntersecting;
      if (seen && !before) requestAnimationFrame(tick);
    }).observe(board);
    still.addEventListener("change", () => (still.matches ? draw(0) : requestAnimationFrame(tick)));
  };
  picture.src = board.dataset.lights;

  buttons.forEach((button, i) => button.addEventListener("click", () => {
    buttons.forEach((b) => b.setAttribute("aria-pressed", b === button));
    mode = i;
    start = performance.now();
    if (light) draw(start);
  }));
})();
