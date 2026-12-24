// The About tab. Uses the helpers from main.js.
const STARTUP_RETRY = 60_000;

invoke("get_version").then((version) => { byId("app-version").textContent = `Version ${version} · Rust Build`; });
onClick("open-github", () => invoke("open_github"));

onClick("check-updates", async () => {
  const button = byId("check-updates");
  const status = byId("update-status");
  button.disabled = true;
  status.textContent = "Checking…";
  try {
    const { update } = await invoke("check_releases");
    if (update) showUpdate(update);
    else status.textContent = "You have the latest version.";
  } catch (error) {
    status.textContent = `Could not check for updates: ${error}.`;
  }
  button.disabled = false;
});

function showUpdate(update) {
  byId("update-status").textContent = `Version ${update.version} is available.`;
  byId("check-updates").hidden = true;
  byId("download-update").hidden = false;
  for (const mark of document.querySelectorAll(".update-mark")) mark.hidden = false;
  byId("update-card").hidden = false;
  showNotes("update-notes", update);
}

// Checks once on startup. Tries again if there is no internet yet, such as after login.
async function checkOnStartup(retries = 3) {
  try {
    const { update } = await invoke("check_releases");
    // The user may have found it already.
    if (update && !byId("check-updates").hidden) showUpdate(update);
  } catch {
    if (retries > 0) setTimeout(checkOnStartup, STARTUP_RETRY, retries - 1);
  }
}
checkOnStartup();

onClick("download-update", async () => {
  const button = byId("download-update");
  const status = byId("update-status");
  button.disabled = true;
  status.textContent = "Downloading…";
  try {
    const version = await invoke("download_update");
    status.textContent = `Version ${version} is ready. Install it now? AurPlayer will close and open again.`;
    button.hidden = true;
    byId("install-update").hidden = false;
  } catch (error) {
    status.textContent = `Could not download the update: ${error}.`;
  }
  button.disabled = false;
});

window.__TAURI__.event.listen("update-progress", ({ payload }) => {
  byId("update-status").textContent = `Downloading… ${payload}%`;
});

onClick("install-update", async () => {
  try {
    await invoke("install_update");
  } catch (error) {
    byId("update-status").textContent = `Could not install the update: ${error}.`;
  }
});

// Release notes of the installed version
let notesLoaded = false;

connectPageTabs("about-pane", async (tab) => {
  if (tab !== "release-notes-tab" || notesLoaded) return;
  notesLoaded = true;
  const notes = byId("release-notes");
  try {
    const { current } = await invoke("check_releases");
    if (current) showNotes("release-notes", current);
    else notes.textContent = "There are no notes for this version yet.";
  } catch (error) {
    notes.textContent = `Could not load the release notes: ${error}.`;
    notesLoaded = false;
  }
});

function showNotes(id, { version, notes }) {
  const title = document.createElement("h4");
  title.textContent = `Version ${version}`;
  byId(id).replaceChildren(title, ...readNotes(notes));
}

// Turns GitHub's text into headings, lists, tables and paragraphs. Leaves out pictures.
function readNotes(notes) {
  const elements = [];
  let heading = null;
  const add = (tag, text) => {
    const element = document.createElement(tag);
    // Every second part was between ** and **.
    element.append(...text.split("**").map((part, index) => {
      if (index % 2 === 0) return part;
      const bold = document.createElement("strong");
      bold.textContent = part;
      return bold;
    }));
    return element;
  };

  for (const line of notes.split("\n")) {
    const text = line
      .replace(/<[^>]*>|!\[.*?\]\(.*?\)/g, "")
      .replace(/\[(.*?)\]\(.*?\)/g, "$1")
      .trim();
    if (!text || text.startsWith("**Full Changelog**")) continue;

    const [, hashes, title] = text.match(/^(#+)\s+(.*)/) ?? [];
    if (hashes) {
      heading = add("h5", title);
      continue;
    }
    // Only shows headings that have something below them.
    if (heading) elements.push(heading);
    heading = null;

    if (text.startsWith("|")) {
      // The line below the header, such as |---|---|.
      if (/^[|:\s-]+$/.test(text)) continue;
      const isHeader = elements.at(-1)?.tagName !== "TABLE";
      if (isHeader) elements.push(document.createElement("table"));
      const row = document.createElement("tr");
      const cells = text.replace(/^\||\|$/g, "").split("|");
      row.append(...cells.map((cell) => add(isHeader ? "th" : "td", cell.trim())));
      elements.at(-1).append(row);
      continue;
    }

    const [, item] = text.match(/^[-*]\s+(.*)/) ?? [];
    if (!item) {
      elements.push(add("p", text));
      continue;
    }
    if (elements.at(-1)?.tagName !== "UL") elements.push(document.createElement("ul"));
    elements.at(-1).append(add("li", item));
  }
  return elements;
}
