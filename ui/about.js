// The About tab. Uses the helpers from main.js.
invoke("get_version").then((version) => { byId("app-version").textContent = `Version ${version} · Rust Build`; });
onClick("open-github", () => invoke("open_github"));
onClick("download-update", () => invoke("open_latest_release"));

onClick("check-updates", async () => {
  const button = byId("check-updates");
  const status = byId("update-status");
  button.disabled = true;
  status.textContent = "Checking…";
  try {
    const { update } = await invoke("check_releases");
    status.textContent = update ? `Version ${update.version} is available.` : "You have the latest version.";
    byId("download-update").hidden = !update;
    button.hidden = update !== null;
    if (update) showNotes(update);
  } catch (error) {
    status.textContent = `Could not check for updates: ${error}.`;
  }
  button.disabled = false;
});

// What's New
let notesLoaded = false;

document.querySelector("[data-pane=about-pane]").addEventListener("click", async () => {
  if (notesLoaded) return;
  notesLoaded = true;
  try {
    const { current } = await invoke("check_releases");
    // Keep the notes of an update that was found in the meantime.
    if (!byId("download-update").hidden) return;
    if (current) showNotes(current);
    else showNotesMessage("There are no notes for this version yet.");
  } catch (error) {
    showNotesMessage(`Could not load the release notes: ${error}.`);
    notesLoaded = false;
  }
});

function showNotesMessage(text) {
  byId("release-notes").textContent = text;
}

function showNotes({ version, notes }) {
  const title = document.createElement("h4");
  title.textContent = `Version ${version}`;
  byId("release-notes").replaceChildren(title, ...readNotes(notes));
}

// Turns GitHub's text into headings, lists and paragraphs. Leaves out pictures.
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
