const { invoke } = window.__TAURI__.core;
const appWindow = window.__TAURI__.window.getCurrentWindow();
const byId = (id) => document.getElementById(id);

invoke("get_settings").then((settings) => {
  document.body.classList.add(`theme-${settings.mini_player_theme}`);
});

// Song info and timeline
const timeline = byId("timeline");
let seeking = false;

function formatTime(seconds) {
  const pad = (number) => String(number).padStart(2, "0");
  const total = Math.floor(seconds);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor(total / 60) % 60;
  const rest = pad(total % 60);
  return hours ? `${hours}:${pad(minutes)}:${rest}` : `${minutes}:${rest}`;
}

function showTime() {
  const { value, max } = timeline;
  timeline.style.setProperty("--played", `${max > 0 ? (value / max) * 100 : 0}%`);
  byId("time").textContent = `${formatTime(value)} / ${formatTime(max)}`;
}

function showImage(image, url) {
  image.hidden = !url;
  if (url && image.src !== url) image.src = url;
}

function showSong(song) {
  byId("title").textContent = song?.title ?? "Nothing is playing";
  byId("artist").textContent = song?.artist ?? "";
  showImage(byId("cover"), song?.image);
  showImage(byId("background"), song?.image);
  byId("like").setAttribute("aria-pressed", song?.liked ?? false);
  document.body.classList.toggle("playing", song?.playing ?? false);

  const locked = song?.locked ?? false;
  for (const id of ["previous", "play-pause", "next", "timeline"]) byId(id).disabled = locked;

  if (seeking) return;
  timeline.max = song?.duration ?? 0;
  timeline.value = song?.position ?? 0;
  showTime();
}

let timer;

// Runs every second. Can be called earlier to show a change sooner.
async function update() {
  clearTimeout(timer);
  try {
    showSong(await invoke("get_player_state"));
  } catch (error) {
    console.error("Could not read the song:", error);
  }
  clearTimeout(timer);
  timer = setTimeout(update, 1000);
}
update();

// Controls
async function control(action) {
  await invoke("control_player", { action });
  // YouTube Music needs a moment to react.
  clearTimeout(timer);
  timer = setTimeout(update, 300);
}

byId("previous").addEventListener("click", () => control("previous"));
byId("play-pause").addEventListener("click", () => control("play_pause"));
byId("next").addEventListener("click", () => control("next"));
byId("like").addEventListener("click", () => control("like"));
byId("expand").addEventListener("click", () => invoke("show_main_window"));

timeline.addEventListener("input", () => {
  seeking = true;
  showTime();
});
timeline.addEventListener("change", async () => {
  await control({ seek: Number(timeline.value) });
  seeking = false;
});

// Drag anywhere to move, double-click to open the main window.
document.addEventListener("mousedown", ({ target, button, detail }) => {
  if (button !== 0 || target.closest("button, input")) return;
  if (detail === 2) invoke("show_main_window");
  else appWindow.startDragging();
});

// Saves the position once, after the window stops moving.
let moveTimer;
appWindow.onMoved(() => {
  clearTimeout(moveTimer);
  moveTimer = setTimeout(() => invoke("save_mini_player_position"), 300);
});
