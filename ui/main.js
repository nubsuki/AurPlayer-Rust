const { invoke } = window.__TAURI__.core;
const appWindow = window.__TAURI__.window.getCurrentWindow();
const byId = (id) => document.getElementById(id);
const onClick = (id, handler) => byId(id).addEventListener("click", handler);

// Top bar
let optionsOpen = false;

async function showOptions(open) {
  await invoke("show_options", { open });
  optionsOpen = open;
  byId("options").classList.toggle("active", open);
  loadParties();
  await loadPlugins();
}

onClick("options", () => showOptions(!optionsOpen));
onClick("back", () => showOptions(false));
onClick("refresh", async () => {
  await showOptions(false);
  await invoke("refresh");
});
onClick("quit", () => invoke("quit"));

onClick("minimize", () => appWindow.minimize());
onClick("maximize", () => appWindow.toggleMaximize());
onClick("close", () => appWindow.close());

// Options tabs
const tabs = document.querySelectorAll(".nav-item");

for (const tab of tabs) {
  tab.addEventListener("click", () => {
    for (const other of tabs) {
      other.classList.toggle("active", other === tab);
      byId(other.dataset.pane).hidden = other !== tab;
    }
    loadPlugins();
    loadParties();
  });
}

// Tabs at the top of a page, such as Host and Join. Returns a function that opens one.
function connectPageTabs(pane, onShow) {
  const pageTabs = byId(pane).querySelectorAll(".page-tab");
  const show = (id) => {
    for (const tab of pageTabs) {
      tab.classList.toggle("active", tab.dataset.tab === id);
      byId(tab.dataset.tab).hidden = tab.dataset.tab !== id;
    }
    onShow(id);
  };
  for (const tab of pageTabs) tab.addEventListener("click", () => show(tab.dataset.tab));
  return show;
}

// App settings
async function connectToggle(id, name, isEnabled, onChange = () => {}) {
  const toggle = byId(id);
  toggle.addEventListener("change", async () => {
    const enabled = toggle.checked;
    try {
      await invoke(`set_${name}`, { enabled });
    } catch (error) {
      console.error("Could not save the setting:", error);
      toggle.checked = !enabled;
    }
    onChange(toggle.checked);
  });
  toggle.checked = await isEnabled;
  onChange(toggle.checked);
}

const settings = invoke("get_settings");
connectToggle("start-with-system", "start_with_system", invoke("get_start_with_system"));
connectToggle("minimize-to-tray", "minimize_to_tray", settings.then((s) => s.minimize_to_tray),
  // The mini player only shows while the app is in the tray.
  (enabled) => { byId("mini-player").disabled = !enabled; });
connectToggle("mini-player", "mini_player", settings.then((s) => s.mini_player));
connectToggle("discord-status", "discord_status", settings.then((s) => s.discord_status));
connectToggle("auto-host", "auto_host", settings.then((s) => s.auto_host));

connectToggle("mini-player-on-top", "mini_player_on_top", settings.then((s) => s.mini_player_on_top));

// Mini player theme
function showTheme(theme) {
  document.querySelector(`[name="mini-player-theme"][value="${theme}"]`).checked = true;
  byId("mini-player-preview").className = `preview theme-${theme}`;
}

settings.then((s) => showTheme(s.mini_player_theme));
document.querySelector(".themes").addEventListener("change", async ({ target }) => {
  try {
    await invoke("set_mini_player_theme", { theme: target.value });
  } catch (error) {
    console.error("Could not save the theme:", error);
  }
  showTheme((await invoke("get_settings")).mini_player_theme);
});

// Plugins
const PANELS_URL = window.__TAURI__.core.convertFileSrc("", "plugin");
const MAX_PANEL_HEIGHT = 400;
// What panels can ask the app for.
const PANEL_COMMANDS = {
  load_settings: "load_plugin_settings",
  save_settings: "save_plugin_settings",
  load_shared: "load_plugin_shared",
  tell: "tell_plugin",
};

const pluginsShown = () => optionsOpen && !byId("plugins-pane").hidden;

function pluginCard(plugin) {
  const card = byId("plugin-card").content.cloneNode(true);
  const find = (selector) => card.querySelector(selector);

  find(".toggle-label").textContent = `${plugin.name} ${plugin.version}`;
  find(".toggle-desc").textContent = plugin.description;
  find(".plugin-status").dataset.plugin = plugin.id;

  for (const { label, value } of plugin.details) {
    const term = document.createElement("dt");
    const description = document.createElement("dd");
    term.textContent = label;
    description.textContent = value;
    find(".plugin-details").append(term, description);
  }

  if (plugin.error !== null) {
    find(".toggle-desc").textContent = plugin.error;
    find(".toggle-desc").classList.add("error");
  }

  const toggle = find(".switch");
  toggle.checked = plugin.enabled;
  toggle.disabled = plugin.error !== null && !plugin.enabled;
  toggle.addEventListener("change", async () => {
    const enabled = toggle.checked;
    const error = await changePlugins("set_plugin_enabled", { id: plugin.id, enabled });
    if (error) toggle.checked = !enabled;
  });
  find("button").addEventListener("click", () =>
    changePlugins("uninstall_plugin", { id: plugin.id }));

  const panel = find(".plugin-panel");
  if (plugin.panel) {
    panel.dataset.plugin = plugin.id;
    panel.src = `${PANELS_URL}${encodeURIComponent(plugin.id)}/${encodeURIComponent(plugin.panel)}`;
  } else {
    panel.remove();
  }
  return card;
}

// Runs one plugin change at a time. Returns the error, if any.
async function changePlugins(command, args) {
  const pane = byId("plugins-pane");
  if (pane.inert) return "Another change is still running.";
  pane.inert = true;
  let failure = "";
  try {
    await invoke(command, args);
  } catch (error) {
    failure = error;
  }
  byId("plugin-error").textContent = failure;
  await loadPlugins();
  pane.inert = false;
  return failure;
}

let shownPlugins;

// Loads the cards only while they are on screen, to save memory.
// Keeps them if nothing changed, because a panel may be busy.
async function loadPlugins() {
  const plugins = pluginsShown() ? await invoke("list_plugins") : [];
  if (JSON.stringify(plugins) !== shownPlugins) {
    shownPlugins = JSON.stringify(plugins);
    showPlugins(plugins);
  }
  await updateStatuses();
}

function showPlugins(plugins) {
  byId("plugin-list").replaceChildren(...plugins.map(pluginCard));
  if (plugins.length === 0) {
    const empty = document.createElement("p");
    empty.className = "empty";
    empty.textContent = "No plugins yet.";
    byId("plugin-list").append(empty);
  }
}

let statusTimer;

// Updates the status texts every second while they are on screen.
async function updateStatuses() {
  clearTimeout(statusTimer);
  if (!pluginsShown() || document.hidden) return;

  const statuses = await invoke("plugin_statuses");
  for (const element of document.querySelectorAll(".plugin-status")) {
    element.textContent = statuses[element.dataset.plugin] ?? "";
  }
  clearTimeout(statusTimer);
  statusTimer = setTimeout(updateStatuses, 1000);
}

document.addEventListener("visibilitychange", updateStatuses);

// Messages from panels, sent by `src-tauri/src/panel-api.js`.
window.addEventListener("message", async ({ source, data }) => {
  const panels = [...document.querySelectorAll(".plugin-panel")];
  const panel = panels.find((frame) => frame.contentWindow === source);
  if (!panel) return;

  if (data.type === "resize") {
    panel.style.height = `${Math.min(data.height, MAX_PANEL_HEIGHT)}px`;
  } else if (data.type === "update") {
    const { script, details } = data;
    const error = await changePlugins("update_plugin", { id: panel.dataset.plugin, script, details });
    source?.postMessage({ id: data.id, error }, "*");
  } else if (data.type in PANEL_COMMANDS) {
    const { settings, message } = data;
    const answer = { id: data.id };
    try {
      const args = { id: panel.dataset.plugin, settings, message };
      answer.result = await invoke(PANEL_COMMANDS[data.type], args);
    } catch (error) {
      answer.error = error;
    }
    source?.postMessage(answer, "*");
  }
});

// Finds plugins that were added or removed by hand.
window.addEventListener("focus", loadPlugins);

onClick("open-plugins", () => invoke("open_plugins_folder"));

window.__TAURI__.webview.getCurrentWebview().onDragDropEvent(async ({ payload }) => {
  const active = pluginsShown();
  byId("drop-zone").classList.toggle("active", active && ["enter", "over"].includes(payload.type));
  if (!active || payload.type !== "drop") return;
  for (const path of payload.paths) await changePlugins("install_plugin", { path });
});
