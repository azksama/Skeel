"use strict";

const $ = selector => document.querySelector(selector);
const all = selector => [...document.querySelectorAll(selector)];
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
// Measurements are from the same public files in every language.
const tokens = characters => Math.ceil(characters / 4);
const total = skills.reduce((sum, item) => sum + tokens(item.fileChars), 0);
const pad = value => String(value).padStart(2, "0");
const batchSize = 5;
const folder = $(".view-demo");
const picker = $("#skill-select");
const query = () => new URL(location.href).searchParams;
const pageFromUrl = () => Math.max(0, skills.findIndex(skill => skill.slug === query().get("skill")));
let exampleIndex = pageFromUrl();
let copy;
let numbers;
const number = value => numbers.format(value);
const amount = value => copy.amount.replace("{n}", number(value));

// A separate SVG layer for each physical sheet keeps the old sheet visible while
// the next one rises. Paint from the back to the front, just like paper in a file.
const front = $(".leaf");
const pages = skills.map((skill, i) => {
  const page = front.cloneNode(true);
  const slot = skills.length - i;
  const x = 31.68 + slot * 9.58;
  const y = 43.86 + slot * 4.49 - 87;
  page.setAttribute("transform", `translate(${x} ${y})`);
  page.classList.toggle("is-current", i === exampleIndex);
  page.dataset.skill = skill.slug;
  page.style.color = skill.color;
  page.querySelector(".symbol").setAttribute("d", skill.icon);
  page.querySelector(".tens").setAttribute("href", "#digit-" + pad(i + 1)[0]);
  page.querySelector(".units").setAttribute("href", "#digit-" + pad(i + 1)[1]);
  if (slot % 4 === 0) page.querySelector(".rest").setAttribute("href", "#tabbed");
  return page;
});
$("#leaves").replaceChildren(...pages.slice().reverse());

const tasks = skills.map((skill, index) => {
  const row = $("#task-option").content.firstElementChild.cloneNode(true);
  row.querySelector("input").value = index;
  row.querySelector(".index").textContent = pad(index + 1);
  $(".choices").append(row);
  picker.add(new Option(`${pad(index + 1)} · ${skill.name}`, skill.slug));

  const segment = document.createElement("i");
  segment.style.flexGrow = tokens(skill.fileChars);
  $("#segments").append(segment);

  const source = document.createElement("li");
  const link = document.createElement("a");
  link.href = skill.source;
  link.textContent = skill.slug;
  const count = document.createElement("span");
  source.append(link, count);
  $("#sources ol").append(source);
  return { row, segment, count };
});

function pageUrl(index) {
  const url = new URL(location.href);
  url.searchParams.set("skill", skills[index].slug);
  return url;
}

function showExample(index, announce = true) {
  const skill = skills[index];
  const locale = document.documentElement.lang;
  const read = tokens(skill.fileChars);
  const search = tokens(skill.searchChars);
  const used = search + read;
  const saved = total - used;
  const percent = number(Math.round(1000 * saved / total) / 10);
  const first = Math.floor(index / batchSize) * batchSize;
  const end = Math.min(first + batchSize, skills.length);
  const changed = index !== exampleIndex;

  // Switching the active class animates two different cards in their own slots.
  pages[exampleIndex].classList.remove("is-current");
  pages[index].classList.add("is-current");
  exampleIndex = index;
  $("#marker").style.transform = `translateX(${index * 6.4}px)`;
  $("#marker").style.stroke = skill.color;
  picker.value = skill.slug;
  $("#position").textContent = `${pad(index + 1)} / ${skills.length}`;
  $("#slug").textContent = $("#file-name").textContent = skill.name;
  $("#range").textContent = `${pad(first + 1)} – ${pad(end)} / ${skills.length}`;
  folder.href = pageUrl((index + 1) % skills.length);
  folder.setAttribute("aria-label", [copy.openDemo, skill.name, $("#position").textContent, copy.next].join(" · "));
  const space = locale.startsWith("zh") || locale === "ja" ? "" : " ";
  const title = "Skeel — " + copy.headline + space + copy.benefit;
  document.title = query().get("skill") === skill.slug ? skill.name + " · " + title : title;

  tasks.forEach(({ row, segment }, i) => {
    row.hidden = i < first || i >= end;
    row.querySelector("input").checked = i === index;
    segment.classList.toggle("selected", i === index);
  });

  $("#total").textContent = $("#full-cost").textContent = number(total);
  $("#used").textContent = $("#read-cost").textContent = number(used);
  $("#savings").textContent = copy.savings.replace("{n}", percent);
  document.documentElement.style.setProperty("--portion", `${100 * used / total}%`);
  $("#source").href = skill.source;
  $("#search").textContent = `search("${skill.query}")`;
  $("#read").textContent = `read("${skill.slug}")`;
  const hits = skill.hits === 1 ? copy.matchOne : copy.matchMany.replace("{n}", skill.hits);
  $("#match").textContent = hits + " · " + amount(search);
  $("#file-cost").textContent = copy.oneFile + " · " + amount(read);
  $("#estimate").textContent = "≈ " + copy.saved.replace("{n}", number(saved));
  $("#formula").textContent = `${number(search)} + ${number(read)} = ${amount(used)}`;
  $("#difference").textContent = `${number(total)} − ${number(used)} = ${amount(saved)}`;
  if (announce && changed) {
    $("#announcement").textContent = [$("#position").textContent, skill.name, copy.tasks[index], $("#estimate").textContent].join(" · ");
    if (!reduced.matches && Element.prototype.animate) {
      $(".trace-body ol").animate([{ opacity: .46, transform: "translateY(4px)" }, { opacity: 1, transform: "none" }], { duration: 230 });
    }
  }
}

function navigate(index) {
  const next = (index + skills.length) % skills.length;
  if (next === exampleIndex) return;
  if (location.protocol.startsWith("http")) history.pushState(null, "", pageUrl(next));
  showExample(next);
}

all("[data-step]").forEach(button => button.addEventListener("click", () => {
  navigate(exampleIndex + Number(button.dataset.step));
}));
picker.addEventListener("change", () => navigate(picker.selectedIndex));
$(".choices").addEventListener("change", event => navigate(Number(event.target.value)));
all("[data-batch]").forEach(button => button.addEventListener("click", () => {
  const batches = Math.ceil(skills.length / batchSize);
  const batch = Math.floor(exampleIndex / batchSize);
  navigate(((batch + Number(button.dataset.batch) + batches) % batches) * batchSize);
}));

function browse(event) {
  if (event.target === picker || event.altKey || event.ctrlKey || event.metaKey) return;
  const radio = event.target.type === "radio";
  let index;
  if (event.key === "ArrowRight" || (radio && event.key === "ArrowDown")) index = exampleIndex + 1;
  else if (event.key === "ArrowLeft" || (radio && event.key === "ArrowUp")) index = exampleIndex - 1;
  else if (event.key === "Home") index = 0;
  else if (event.key === "End") index = skills.length - 1;
  else return;
  event.preventDefault();
  navigate(index);
  if (radio) tasks[exampleIndex].row.querySelector("input").focus();
}
$(".files").addEventListener("keydown", browse);
$(".choices").addEventListener("keydown", browse);

let start;
let handledPointer = false;
folder.addEventListener("pointerdown", event => {
  if (!event.isPrimary || event.button !== 0) return;
  handledPointer = false;
  start = { id: event.pointerId, x: event.clientX, y: event.clientY, time: event.timeStamp };
  folder.setPointerCapture(event.pointerId);
});
folder.addEventListener("pointercancel", () => { start = null; });
folder.addEventListener("pointerup", event => {
  if (start?.id !== event.pointerId) return;
  const dx = event.clientX - start.x;
  const dy = event.clientY - start.y;
  // A browser may suppress the synthetic click immediately after a swipe.
  const tap = event.pointerType === "touch" && event.timeStamp - start.time < 450 && Math.hypot(dx, dy) < 10;
  const swipe = Math.abs(dx) >= 38 && Math.abs(dx) >= 1.4 * Math.abs(dy);
  start = null;
  if (!tap && !swipe) return;
  handledPointer = true;
  navigate(exampleIndex + (tap || dx < 0 ? 1 : -1));
});
folder.addEventListener("click", event => {
  if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
  event.preventDefault();
  if (!handledPointer || event.detail === 0) navigate(exampleIndex + 1);
  handledPointer = false;
});
folder.addEventListener("dragstart", event => event.preventDefault());
all("[data-step], .page-select svg, #skill-select, .choices, .task-pages, #sources").forEach(el => el.removeAttribute("hidden"));

const labels = all("[data-i18n]");
const names = all("[data-label]");
const description = $('meta[name="description"]');
const french = {
  ...translations.fr,
  meta: description.content,
  ...Object.fromEntries(labels.map(el => [el.dataset.i18n, el.textContent])),
  ...Object.fromEntries(names.map(el => [el.dataset.label, el.getAttribute("aria-label")]))
};
const language = $(".language");
const trigger = $(".language-trigger");
const options = $("#language-options");
const languages = all("[data-lang]");
const menu = $(".menu");

function setLanguage(lang) {
  const active = languages.find(el => el.dataset.lang === lang) || languages[0];
  const locale = active.dataset.lang;
  copy = locale === "fr" ? french : translations[locale];
  document.documentElement.lang = locale;
  numbers = new Intl.NumberFormat(locale);
  tasks.forEach(({ row, count }, i) => {
    row.querySelector(".task-label").textContent = copy.tasks[i];
    count.textContent = amount(tokens(skills[i].fileChars));
  });
  description.content = copy.meta;
  labels.forEach(el => { el.textContent = copy[el.dataset.i18n]; });
  names.forEach(el => el.setAttribute("aria-label", copy[el.dataset.label]));
  if ($("#download").hasAttribute("aria-busy")) {
    $("#download span").textContent = $("#download-status").textContent = copy.checking;
  }
  languages.forEach(el => el.setAttribute("aria-checked", String(el === active)));
  $("#current-language").textContent = active.querySelector("span").textContent;
  trigger.querySelector("img").src = active.querySelector("img").src;
  showExample(exampleIndex, false);
}

function closeLanguages(restoreFocus = false) {
  options.hidden = true;
  trigger.setAttribute("aria-expanded", "false");
  if (restoreFocus) trigger.focus();
}

function openLanguages() {
  setMenu(false);
  options.hidden = false;
  trigger.setAttribute("aria-expanded", "true");
  options.querySelector('[aria-checked="true"]').focus();
}

trigger.addEventListener("click", () => options.hidden ? openLanguages() : closeLanguages());
trigger.addEventListener("keydown", event => {
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
  event.preventDefault();
  openLanguages();
});
options.addEventListener("keydown", event => {
  const index = languages.indexOf(document.activeElement);
  const count = languages.length;
  let next;
  switch (event.key) {
    case "ArrowDown": next = (index + 1) % count; break;
    case "ArrowUp": next = (index + count - 1) % count; break;
    case "Home": next = 0; break;
    case "End": next = count - 1; break;
    case "Escape": event.preventDefault(); closeLanguages(true); return;
    case "Tab":
      // Let forward tabbing move to the next control in the header.
      if (event.shiftKey) { event.preventDefault(); closeLanguages(true); }
      return;
    default:
      if (!/^[a-z]$/i.test(event.key) || event.ctrlKey || event.metaKey || event.altKey) return;
      next = languages.findIndex(el => el.dataset.lang.startsWith(event.key.toLowerCase()));
      if (next < 0) return;
  }
  event.preventDefault();
  languages[next].focus();
});
languages.forEach(button => button.addEventListener("click", () => {
  const lang = button.dataset.lang;
  const url = new URL(location.href);
  if (lang === "fr") url.searchParams.delete("lang");
  else url.searchParams.set("lang", lang);
  if (url.protocol.startsWith("http")) history.replaceState(history.state, "", url);
  setLanguage(lang);
  closeLanguages(true);
}));
setLanguage(query().get("lang"));
window.addEventListener("popstate", () => {
  const lang = query().get("lang") || "fr";
  if (lang !== document.documentElement.lang) setLanguage(lang);
  showExample(pageFromUrl());
});
language.hidden = false;

menu.hidden = false;
const menuOpen = () => menu.getAttribute("aria-expanded") === "true";
function setMenu(open) {
  menu.setAttribute("aria-expanded", String(open));
  menu.querySelector("path").setAttribute("d", open ? "M4 4L20 20M4 20L20 4" : "M1 7h22M1 17h22");
}
menu.addEventListener("click", () => setMenu(!menuOpen()));
document.addEventListener("keydown", event => {
  if (event.key === "Escape" && menuOpen()) {
    setMenu(false);
    menu.focus();
  }
});
document.addEventListener("click", event => {
  if (!language.contains(event.target) && !options.hidden) closeLanguages();
  if (!menu.contains(event.target) && menuOpen()) setMenu(false);
});
document.addEventListener("focusin", event => {
  if (!language.contains(event.target) && !options.hidden) closeLanguages();
  if (!event.target.closest(".masthead") && menuOpen()) setMenu(false);
});
matchMedia("(max-width: 920px)").addEventListener("change", () => setMenu(false));

function reveal(fragment) {
  const target = document.getElementById(fragment === "#compatibility" ? "clients" : fragment.slice(1));
  if (target instanceof HTMLDetailsElement) target.open = true;
}
all('a[href^="#"]').forEach(link => link.addEventListener("click", () => reveal(link.hash)));
window.addEventListener("hashchange", () => reveal(location.hash));
reveal(location.hash);

/* Check availability only when a visitor asks for a package.
   Links are built from fixed filenames, never taken from an API response. */
const release = "https://github.com/azksama/Skeel/releases/latest/download/";
const setup = "Skeel-win-Setup.exe";
const download = $("#download");
const extensions = $("#extensions");
let pending;

async function getPackages() {
  const request = new AbortController();
  const timeout = setTimeout(() => request.abort(), 4200);
  try {
    const response = await fetch("https://api.github.com/repos/azksama/Skeel/releases/latest", {
      credentials: "omit", referrerPolicy: "no-referrer", signal: request.signal
    });
    if (!response.ok) return new Set();
    const data = await response.json();
    if (data.draft || data.prerelease || !Array.isArray(data.assets)) return new Set();
    return new Set(data.assets.filter(asset => asset.state === "uploaded" && asset.size > 0).map(asset => asset.name));
  } catch {
    return new Set();
  } finally {
    clearTimeout(timeout);
  }
}

async function packages() {
  pending ??= getPackages();
  const assets = await pending;
  pending = null;
  if (assets.has(setup)) download.href = release + setup;
  for (const link of all("[data-asset]")) {
    if (!assets.has(link.dataset.asset)) continue;
    link.href = release + link.dataset.asset;
    link.hidden = false;
    $(".packages").hidden = false;
  }
}

extensions.addEventListener("toggle", () => {
  if (extensions.open) packages();
});
download.addEventListener("click", async event => {
  if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey || download.hash !== "#obtenir") return;
  event.preventDefault();
  if (download.hasAttribute("aria-busy")) return;
  const status = $("#download-status");
  download.setAttribute("aria-busy", "true");
  const label = download.querySelector("span");
  label.textContent = status.textContent = copy.checking;
  await packages();
  label.textContent = copy.download;
  status.textContent = "";
  download.removeAttribute("aria-busy");
  if (download.hash === "#obtenir") {
    location.hash = "obtenir";
    $("#obtenir").focus({ preventScroll: true });
  } else {
    location.assign(download.href);
  }
});
