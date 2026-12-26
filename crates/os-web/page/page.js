// The page around SalmOS. It writes down what the visitor does, one line of JSON each, and shows the
// pictures that come back. The other end is `src/page.rs`.
"use strict";

const canvas = document.querySelector("canvas");
const keyboard = document.querySelector("textarea");
const main = document.querySelector("main");
const status = document.getElementById("status");
const about = document.getElementById("about");
const paper = canvas.getContext("2d", { alpha: false });
const IS_MAC = /Mac|iPhone|iPad/.test(navigator.platform);
// SalmOS needs at least this much room. On a smaller page the picture shrinks.
const LEAST = { w: 960, h: 600 };

let events = [];
let moved = null; // Only the last place of the mouse counts.
let zoom = 1, ratio = 1;
let isOver = false; // The program has stopped.

function tell(event, more) {
  tellMove();
  events.push({ event, ...more });
}
function tellMove() {
  if (moved) events.push({ event: "move", ...moved });
  moved = null;
}

function fail(words) {
  isOver = true;
  status.textContent = words;
  status.hidden = false;
}

// `salmos-web.js` looks for this object, and adds `FS`, the files in memory.
var Module = {
  onRuntimeInitialized() { requestAnimationFrame(frame); },
  onAbort() { fail("SalmOS stopped because of a mistake in it. Load the page again to start over."); },
  printErr: (text) => console.error(text),
};
addEventListener("error", (error) => {
  if (error.target?.src) fail("SalmOS could not be loaded. Load the page again, or try a newer browser.");
}, true);

// The program runs once for each frame too, so an answer is on the screen one frame later.
function frame() {
  if (isOver) return;
  requestAnimationFrame(frame);
  tellMove();
  const { FS } = Module;
  if (events.length && FS.analyzePath("/page").exists && !FS.analyzePath("/page/events").exists) {
    FS.writeFile("/page/events", events.map((event) => JSON.stringify(event)).join("\n"));
    events = [];
  }
  if (!FS.analyzePath("/page/news").exists) return;
  const news = JSON.parse(FS.readFile("/page/news", { encoding: "utf8" }));
  FS.unlink("/page/news");
  canvas.style.cursor = news.pointer;
  if (news.w) show(news, FS.readFile("/page/picture"));
  if (news.paste) paste();
}

// Paste in a menu of SalmOS. Without a permission to read, SalmOS pastes what was copied in it.
async function paste() {
  try {
    tell("paste", { text: await navigator.clipboard.readText() });
  } catch {
    tell("paste");
  }
}

function show(news, pixels) {
  // The picture can be a bit larger than the screen, and then the edge is cut off.
  const [w, h] = news.pixels;
  if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
  paper.putImageData(new ImageData(new Uint8ClampedArray(pixels.buffer), news.w, news.h), 0, 0);
  if (!status.hidden) {
    status.hidden = true;
    showExamples(news.scenes);
    keyboard.focus({ preventScroll: true });
  }
  if (news.copied !== undefined) navigator.clipboard?.writeText(news.copied).catch(() => {});
  const isFull = Boolean(document.fullscreenElement);
  if (news.full_screen && !isFull) main.requestFullscreen?.().catch(() => tell("full_screen", { on: false }));
  if (!news.full_screen && isFull) document.exitFullscreen();
}

function showExamples(scenes) {
  const nav = document.querySelector("nav");
  for (const { id, title } of [...scenes, { id: null, title: "Empty desktop" }]) {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = title;
    button.addEventListener("click", () => {
      for (const other of nav.children) other.setAttribute("aria-pressed", other === button);
      tell("scene", { id });
      keyboard.focus({ preventScroll: true });
    });
    nav.append(button);
  }
}

function fit() {
  const room = { w: main.clientWidth, h: main.clientHeight };
  zoom = Math.min(1, room.w / LEAST.w, room.h / LEAST.h);
  // More than two would only make it slow.
  ratio = Math.min(2, Math.max(1, devicePixelRatio * zoom));
  const pixels = (room, least) => Math.round(Math.max(least, room / zoom) * ratio);
  const w = pixels(room.w, LEAST.w), h = pixels(room.h, LEAST.h);
  canvas.style.width = `${w / ratio}px`;
  canvas.style.height = `${h / ratio}px`;
  canvas.style.transform = `scale(${zoom})`;
  tell("size", { w, h, scale: ratio });
}
new ResizeObserver(fit).observe(main);

about.addEventListener("click", () => {
  const limits = document.getElementById("limits");
  limits.hidden = !limits.hidden;
  about.setAttribute("aria-expanded", !limits.hidden);
});
document.addEventListener("fullscreenchange", () => {
  if (!document.fullscreenElement) tell("full_screen", { on: false });
});

// The mouse, and a finger that works like one. Everything is in pixels of the picture.
const place = (event) => {
  const edge = canvas.getBoundingClientRect(), by = ratio / zoom;
  return { x: Math.floor((event.clientX - edge.left) * by), y: Math.floor((event.clientY - edge.top) * by) };
};
canvas.addEventListener("pointermove", (event) => { moved = place(event); });
canvas.addEventListener("pointerleave", () => tell("leave"));
canvas.addEventListener("pointerdown", (event) => {
  if (event.button !== 0 && event.button !== 2) return;
  event.preventDefault();
  keyboard.focus({ preventScroll: true });
  moved = place(event);
  if (event.button === 2 || (IS_MAC && event.ctrlKey)) return tell("right_click", place(event));
  canvas.setPointerCapture(event.pointerId);
  tell("down", {
    ...place(event), ctrl: event.ctrlKey || event.metaKey, shift: event.shiftKey, alt: event.altKey,
  });
});
canvas.addEventListener("pointerup", (event) => { if (event.button === 0) tell("up", place(event)); });
canvas.addEventListener("pointercancel", (event) => tell("up", place(event)));
// SalmOS has menus of its own, also for the Menu key.
for (const it of [canvas, keyboard]) it.addEventListener("contextmenu", (event) => event.preventDefault());
canvas.addEventListener("wheel", (event) => {
  event.preventDefault();
  const dy = Math.trunc((event.deltaMode === 1 ? event.deltaY * 33 : event.deltaY) * ratio);
  if (dy) tell("wheel", { dy });
}, { passive: false });

// The keyboard goes to a field that nobody sees, because that is how a browser types accents and
// other alphabets.
const NAMES = {
  Enter: "enter", Escape: "escape", Tab: "tab", Backspace: "backspace", Delete: "delete", ArrowLeft: "left",
  ArrowRight: "right", ArrowUp: "up", ArrowDown: "down", Home: "home", End: "end", PageUp: "pageup",
  PageDown: "pagedown", Insert: "insert", ContextMenu: "menu", " ": "space", "+": "plus",
};
keyboard.addEventListener("keydown", (event) => {
  if (event.isComposing) return;
  const ctrl = event.ctrlKey || (IS_MAC && event.metaKey);
  const isText = event.key.length === 1 && (IS_MAC ? !ctrl : ctrl === event.altKey && !event.metaKey);
  const isPaste = ctrl && !event.altKey && event.key.toLowerCase() === "v";
  const isKnown = event.key.length === 1 || NAMES[event.key] || /^F\d+$/.test(event.key);
  // F5 and F12 stay with the browser.
  if (isText || isPaste || !isKnown || ["F5", "F12"].includes(event.key)) return;
  event.preventDefault();
  if (event.repeat && event.key[0] === "F") return;
  const held = [ctrl && "ctrl", event.altKey && "alt", event.shiftKey && "shift"].filter(Boolean);
  tell("keys", { keys: [...held, NAMES[event.key] ?? event.key.toLowerCase()].join("+") });
});
const takeText = () => {
  if (keyboard.value) tell("text", { text: keyboard.value });
  keyboard.value = "";
};
keyboard.addEventListener("input", (event) => { if (!event.isComposing) takeText(); });
keyboard.addEventListener("compositionend", takeText);
keyboard.addEventListener("paste", (event) => {
  event.preventDefault();
  tell("paste", { text: event.clipboardData.getData("text/plain") });
});
