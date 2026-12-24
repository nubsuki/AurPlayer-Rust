// The Listen Along tab. Uses the helpers from main.js.
const PARTY_REFRESH = 3000;
// Same as on the website, so the pictures match.
const AVATAR_URL = "https://api.dicebear.com/10.x/constellation/svg?backgroundColor=1c1c1f&constellationColor=f0f0f2&seed=";
// The server limits how often we can ask.
const MEMBER_LOADS = 8;
const MIN_NAME_LENGTH = 3;
const CARD_AVATARS = 4;

let username = "";
let partyStatus = { connecting: false, party: null, message: "" };
let openParties = [];

const partiesShown = () =>
  optionsOpen && !byId("listen-along-pane").hidden && !byId("join-tab").hidden && !document.hidden;

// Returns whether it worked.
async function tryParty(command, args) {
  let failure = "";
  try {
    await invoke(command, args);
  } catch (error) {
    failure = error;
  }
  byId("host-error").textContent = failure;
  byId("join-error").textContent = failure;
  return !failure;
}

// Host and Join tabs
const partyTabs = document.querySelectorAll(".party-tab");

function showPartyTab(id) {
  for (const tab of partyTabs) {
    tab.classList.toggle("active", tab.dataset.tab === id);
    byId(tab.dataset.tab).hidden = tab.dataset.tab !== id;
  }
  loadParties();
}

for (const tab of partyTabs) {
  tab.addEventListener("click", () => showPartyTab(tab.dataset.tab));
}

onClick("choose-name", () => {
  showPartyTab("host-tab");
  byId("username").focus();
});

// Host tab
const nameInput = byId("username");

async function saveName() {
  const name = nameInput.value.trim();
  if (name === username) return true;
  if (!await tryParty("set_username", { name })) return false;
  username = name;
  showPartyStatus();
  return true;
}

nameInput.addEventListener("input", showPartyStatus);
nameInput.addEventListener("change", saveName);

byId("host-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  if (await saveName()) await tryParty("host_party");
});
onClick("stop-party", () => tryParty("stop_party"));

onClick("copy-code", async () => {
  await navigator.clipboard.writeText(byId("party-code").textContent);
  byId("copy-code").textContent = "Copied";
  setTimeout(() => { byId("copy-code").textContent = "Copy"; }, 1500);
});

function createAvatar(name) {
  const avatar = document.createElement("span");
  avatar.className = "avatar";
  // Shows the first letter if the picture does not load.
  avatar.textContent = name.charAt(0).toUpperCase();
  if (name) {
    const image = new Image();
    image.alt = "";
    image.addEventListener("error", () => image.remove());
    image.src = AVATAR_URL + encodeURIComponent(name);
    avatar.append(image);
  }
  return avatar;
}

function memberChip(name) {
  const chip = document.createElement("span");
  chip.className = "member";
  chip.append(createAvatar(name), name);
  return chip;
}

let shownAvatar;

function showOwnAvatar() {
  if (shownAvatar === username) return;
  shownAvatar = username;
  byId("own-avatar").replaceChildren(createAvatar(username));
}

function showPartyStatus() {
  showOwnAvatar();
  const { connecting, party, message } = partyStatus;
  const hosting = party?.hosting ?? false;
  const name = nameInput.value.trim();

  let title = "Host a party";
  let hint = "Others hear what you play.";
  if (connecting) title = "Connecting…";
  if (hosting) title = "You are hosting";
  if (party && !hosting) hint = `This leaves ${party.host_name}'s party.`;
  byId("host-title").textContent = title;
  byId("host-hint").textContent = message || hint;


  // The name cannot change during a party.
  nameInput.disabled = connecting || party !== null;
  byId("name-length").textContent = `${name.length}/${nameInput.maxLength}`;
  byId("host-party").hidden = connecting || hosting;
  byId("host-party").disabled = name.length < MIN_NAME_LENGTH;
  byId("stop-party").hidden = !connecting && !hosting;
  byId("auto-host").disabled = !username;

  byId("party-info").hidden = !hosting;
  byId("party-code").textContent = party?.code ?? "";
  const members = party?.members ?? [];
  byId("party-members").replaceChildren(...members.length ? members.map(memberChip) : ["Nobody yet"]);

  byId("name-needed").hidden = username !== "";
  byId("join-message").textContent = connecting && !message ? "Connecting…" : message;
  showOpenParties();
}

// Join tab
function partyCard(party) {
  const card = byId("open-party-card").content.cloneNode(true);
  const find = (selector) => card.querySelector(selector);
  const { song, artist, thumbnail, isPlaying } = party.state;

  find(".party-host").textContent = party.hostName;
  find(".party-song").textContent = song || "No song yet";
  find(".party-artist").textContent = song && !isPlaying ? `${artist} · Paused` : artist;
  find(".host-avatar").append(createAvatar(party.hostName));
  find(".avatar-stack").append(...party.members.slice(0, CARD_AVATARS).map(createAvatar));
  find(".party-count").textContent = party.memberCount;
  find(".party-listeners").textContent = party.members.join(", ") || "Nobody has joined yet";
  if (thumbnail) find("img").src = thumbnail;

  const current = partyStatus.party;
  const button = find("button");
  if (current?.code !== party.id) {
    button.disabled = !username || partyStatus.connecting;
    button.addEventListener("click", async () => {
      button.disabled = true;
      await tryParty("join_party", { code: party.id });
      button.disabled = false;
    });
  } else if (current.hosting) {
    button.disabled = true;
    button.textContent = "Your party";
  } else {
    find(".open-party").classList.add("joined");
    button.textContent = "Leave";
    button.addEventListener("click", () => tryParty("stop_party"));
  }
  return card;
}

let shownParties;

function showOpenParties() {
  const search = byId("party-search").value.trim().toLowerCase();
  const matches = openParties.filter(({ id, hostName }) =>
    hostName.toLowerCase().includes(search) || id.toLowerCase().includes(search));

  // Redrawing for nothing could lose a click.
  const { connecting, party } = partyStatus;
  const next = JSON.stringify([matches, connecting, party?.code, party?.hosting, username, search]);
  if (next === shownParties) return;
  shownParties = next;

  byId("party-list").replaceChildren(...matches.map(partyCard));
  if (matches.length === 0) {
    const empty = document.createElement("p");
    empty.className = "no-parties";
    empty.textContent = search ? "No party matches your search." : "No open parties right now.";
    byId("party-list").append(empty);
  }
}

byId("party-search").addEventListener("input", showOpenParties);

// Only asks again when the number of listeners changed.
async function loadMembers(parties) {
  const known = new Map(openParties.map((party) => [party.id, party]));
  let loads = 0;
  await Promise.all(parties.map(async (party) => {
    const old = known.get(party.id);
    party.members = old?.members ?? [];
    if (party.members.length === party.memberCount || loads++ >= MEMBER_LOADS) return;
    try {
      party.members = await invoke("list_party_members", { code: party.id });
    } catch {
      // Try again in the next round.
    }
  }));
}

let partyTimer;

async function loadParties() {
  clearTimeout(partyTimer);
  if (!partiesShown()) return;
  try {
    const parties = await invoke("list_open_parties");
    await loadMembers(parties);
    openParties = parties;
    byId("server-error").textContent = "";
  } catch (error) {
    openParties = [];
    byId("server-error").textContent = `Could not load the parties: ${error}.`;
  }
  showOpenParties();
  clearTimeout(partyTimer);
  partyTimer = setTimeout(loadParties, PARTY_REFRESH);
}

document.addEventListener("visibilitychange", loadParties);

window.__TAURI__.event.listen("listen-along", ({ payload }) => {
  partyStatus = payload;
  showPartyStatus();
  loadParties();
});

Promise.all([settings, invoke("get_party_status")]).then(([saved, status]) => {
  username = saved.username;
  nameInput.value = username;
  partyStatus = status;
  showPartyStatus();
});
