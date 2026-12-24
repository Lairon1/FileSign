"use strict";

const $ = selector => document.querySelector(selector);
const header = $("header"), content = $("#content"), footer = $("footer");
let state = {revision: 0};
let picker = null;

function send(action, args = {}) {
  window.ipc.postMessage(JSON.stringify({action, revision: state.revision, ...args}));
}

// All document and certificate fields are added as text, never as HTML.
function node(tag, cls, ...children) {
  const item = document.createElement(tag);
  if (cls) item.className = cls;
  item.append(...children.filter(c => c != null && c !== ""));
  return item;
}

function button(label, action, cls = "") {
  const b = node("button", cls, label);
  b.type = "button";
  b.onclick = typeof action === "function" ? action : () => send(action);
  return b;
}

function action(label, cmd, enabled = true, primary = false) {
  const b = button(label, cmd, primary ? "primary" : "");
  b.disabled = !enabled;
  footer.append(b);
  return b;
}

function title(label, cls) {
  const heading = node("h1", cls, label);
  heading.tabIndex = -1;
  content.append(heading);
}

function status(text, cls = "note") {
  if (!text) return;
  const item = node("p", "status " + cls, text);
  item.setAttribute("role", cls === "error" ? "alert" : "status");
  content.append(item);
}

function filename(file, tag = "span") {
  const chars = Array.from(file.name);
  const end = chars.length > 18 ? chars.splice(-12).join("") : "";
  const result = node(tag, "filename", node("span", "head", chars.join("")), node("span", "tail", end));
  result.title = file.path;
  return result;
}

function doc(file, cmd) {
  const kind = /\.xml$/i.test(file.name) ? "xml" : /\.sig$/i.test(file.name) ? "sig" : "plain";
  const interactive = !!cmd && !state.demo && !state.busy;
  const line = node(interactive ? "button" : "div", "doc " + kind,
    $("#file-icon").content.cloneNode(true),
    node("span", "", filename(file, "b"),
      node("small", "", node("bdi", "", state.demo ? file.folder.replaceAll("\\", " \\ ") : file.folder))));
  line.title = file.path;
  if (interactive) {
    line.title += "\nНажмите, чтобы выбрать другой файл";
    line.querySelector(".filename").title = line.title;
    line.setAttribute("aria-label", "Выбрать другой файл. " + file.path);
    line.onclick = () => send(cmd);
  }
  content.append(line);
}

function destination(file, allowChange) {
  const editable = allowChange && !state.demo && !state.busy;
  const name = filename(file, editable ? "button" : "span");
  if (editable) {
    name.title += "\nНажмите, чтобы изменить место сохранения";
    name.setAttribute("aria-label", "Сохранить в другое место. " + file.path);
    name.onclick = () => send("output");
  }
  content.append(node("div", "path", node("span", "", "Файл подписи"), name));
  if (file.folder !== state.document.folder) content.append(node("small", "", file.folder));
}

function identity(c) {
  return [c.org, c.inn ? "ИНН " + c.inn : ""].filter(Boolean).join(" · ");
}

function inDetail(c) {
  return [c.period, c.serial ? "№ " + c.serial : ""].filter(Boolean).join(" · ");
}

function section(label, change) {
  const link = button("Изменить", change, "link");
  link.disabled = !!state.busy;
  content.append(node("div", "khead", label, link));
}

function credentials(s) {
  section("Сертификат подписанта", "pick");
  const c = s.certificate;
  const key = button("", "pick", "key");
  key.setAttribute("aria-label", "Выбрать сертификат");
  key.disabled = !!s.busy;
  if (c) {
    key.append(node("span", "", node("b", "", c.name || "Без имени"),
      node("small", "", c.org || identity(c) || "№ " + c.serial)),
      node("span", c.eligible ? "valid" : "error", c.eligible ? "Действует до " + c.until : c.reason));
    key.title = [c.name, identity(c), inDetail(c)].join("\n");
    content.append(key);
    const explanation = node("details", "match" + (s.mismatch ? " warn" : ""),
      node("summary", "", s.auto ? "Сертификат выбран по данным МЧД" : "Сертификат выбран вручную"),
      node("p", "", s.explanation), node("p", "", [identity(c), inDetail(c)].filter(Boolean).join(" · ")));
    content.append(explanation);
    if (s.mismatch) status("Сверьте подписанта с доверенностью перед подписанием.", "warn");
  } else {
    key.append(node("span", "", node("b", "", s.loading ? "Загружаем сертификаты…" : "Выбрать сертификат"),
      node("small", "", s.mchd && !s.loading && !s.mchd.manual
        ? "Нет однозначного совпадения с данными МЧД."
        : "Поиск по ФИО, организации, ИНН или серийному номеру")));
    content.append(key);
  }
}

function sign(s) {
  const m = s.mchd;
  title(m ? "Подписать доверенность" : "Подписать файл");
  doc(s.document, "open");
  if (m) {
    const grid = node("dl", "info");
    function row(name, value) { grid.append(node("dt", "", name), node("dd", "", value || "Не указано")); }
    row("Доверитель", m.issuer);
    row(m.representatives.length > 1 ? "Представители" : "Представитель", m.representatives.join(" · "));
    row("Срок действия", m.issued && m.until ? m.issued + " – " + m.until : "Не удалось определить");
    content.append(grid);
    status(m.manual, "warn");
  }
  credentials(s);
  destination(s.output, true);
  action("Отмена", "close");
  action("Подписать", "proceed", s.ready, true);
}

function verify(s) {
  title("Проверить подпись");
  doc(s.document, "open");
  section("Исходный документ", "original");
  if (s.original) {
    const key = button("", "original", "key");
    key.title = s.original.path;
    key.append(node("span", "", filename(s.original, "b"), node("small", "", s.original.folder)));
    key.disabled = !!s.busy;
    content.append(key);
  } else {
    content.append(button("Выберите файл, для которого создана подпись", "original", "key"));
  }
  action("Отмена", "close");
  action("Проверить", "proceed", s.ready, true);
}

function confirmSign(s) {
  title("Подтвердите подписание");
  doc(s.document);
  const c = s.certificate;
  content.append(node("div", "box", node("b", "", c.name), identity(c), node("small", "", inDetail(c))));
  if (s.mismatch) status("Реквизиты сертификата не удалось подтвердить по МЧД. Проверьте подписанта.", "warn");
  if (s.replace) {
    status("Файл подписи уже существует. Заменить его после успешной проверки новой подписи?", "warn");
    content.append(node("small", "", s.output.path));
  }
  action("Назад", "back");
  action(s.replace ? "Заменить" : "Подписать", "confirm", s.ready, true);
}

function result(s) {
  if (s.demo) {
    title("Пример успешного подписания");
    doc(s.document);
    destination(s.output, false);
    status("Это демонстрация. Файлы не создавались.");
    action("Вернуться", "back", true, true);
    return;
  }
  const r = s.report;
  title(r.saved ? "Подпись сохранена" : r.message, r.valid ? "good" : "error");
  doc(s.original || s.document);
  destination(r.saved || s.document, false);
  if (r.saved) status(r.message, "good");
  for (const {cert, trust} of r.signers) {
    content.append(node("div", "box", node("b", "", cert.name || "Подписант"), identity(cert),
      node("small", "", inDetail(cert)), node("p", trust.startsWith("Доверие к") ? "good" : "warn", trust)));
  }
  status("Доверие к сертификату проверено на текущий момент.");
  if (r.saved && s.mchd) status("Для регистрации МЧД загрузите исходный XML и файл .sig на сайт ФНС.");
  action("Назад", "back");
  if (r.saved) action("Показать в Проводнике", "reveal");
  action("Закрыть", "close", true, true);
}

function empty(s) {
  title(s.busy || "Выберите файл");
  if (s.busy) return;
  content.append(node("div", "drop", node("b", "", "Перетащите файл в это окно"),
    "Выберите документ для подписания или файл .sig для проверки."));
  action("Отмена", "close");
  action("Открыть файл", "open", true, true);
}

function chooseCertificate(s) {
  title("Выбрать сертификат");
  const search = node("input");
  search.type = "search";
  search.autocomplete = "off";
  search.spellcheck = false;
  search.maxLength = 256;
  search.placeholder = "Например, Маяк или AF01";
  const count = node("span");
  count.setAttribute("role", "status");
  const list = node("div", "items" + (s.certs.length < 3 ? " compact" : ""));
  list.setAttribute("role", "radiogroup");
  list.setAttribute("aria-label", "Сертификаты");
  const refresh = button("Обновить", "refresh", "link");
  refresh.disabled = s.loading;
  refresh.hidden = s.demo;
  content.append(node("label", "", "Поиск по ФИО, организации, ИНН или серийному номеру", search),
    node("div", "count", count, refresh), list);
  action("Назад", "back");
  const apply = action("Выбрать", () => {
    const checked = list.querySelector(".item:not([hidden]) input:checked:enabled");
    if (checked && !apply.disabled) send("apply", {index: Number(checked.value), query: search.value});
  }, false, true);
  const rows = s.certs.map((c, i) => {
    const radio = node("input");
    radio.type = "radio";
    radio.name = "cert";
    radio.value = i;
    radio.checked = s.selected === i;
    radio.disabled = !c.eligible || s.loading;
    const label = node("label", "item", radio, node("span", "",
      node("b", "", c.name || "Без имени"), identity(c), node("small", "", inDetail(c)),
      c.reason ? node("em", "", c.reason) : null));
    list.append(label);
    return label;
  });
  let pending = false;
  function enable() {
    apply.disabled = pending || !list.querySelector(".item:not([hidden]) input:checked:enabled");
  }
  list.onchange = enable;
  picker = function (query, matches) {
    if (search.value !== query) return;
    pending = false;
    const visible = new Set(matches);
    rows.forEach((row, i) => row.hidden = !visible.has(i));
    count.textContent = s.loading ? "Обновляем список…" : !rows.length
      ? "Сертификаты не найдены. Подключите носитель и обновите список."
      : matches.length ? "Найдено " + matches.length + " из " + rows.length
      : "Совпадений нет. Измените запрос или очистите строку поиска.";
    list.scrollTop = 0;
    enable();
  };
  search.oninput = () => {
    pending = true;
    enable();
    send("filter", {query: search.value});
  };
  picker("", rows.map((_, i) => i));
  search.focus({preventScroll: true});
  list.querySelector("input:checked")?.closest("label").scrollIntoView({block: "nearest"});
}

function resize() {
  // Compute natural content height independently of any scrolling on small displays.
  const list = $(".items:not(.compact)");
  const extra = list ? 306 - list.offsetHeight : 0;
  const height = [header, content, footer].reduce((h, el) => h + el.getBoundingClientRect().height, 2);
  send("resize", {height: Math.ceil(height + extra)});
}

function render(next) {
  if (next.revision < state.revision) return;
  if (next.matches) {
    if (next.revision === state.revision) picker?.(next.query, next.matches);
    return;
  }
  const previous = state.screen;
  state = next;
  adaptToDisplay();
  picker = null;
  $("#demo").hidden = !state.demo;
  $("#close").disabled = !!state.busy;
  content.replaceChildren();
  footer.replaceChildren();
  content.className = state.screen;
  const pages = {empty, sign, verify, picker: chooseCertificate, confirm: confirmSign, result};
  pages[state.screen](state);
  content.inert = !!state.busy;
  if (state.screen === "sign" || state.screen === "verify") status(state.notice);
  status(state.error, "error");
  if (state.busy) {
    footer.replaceChildren(node("span", "busy", state.busy));
    if (state.screen === "sign") status("Введите PIN в окне КриптоПро или отмените запрос.");
  }
  $("main").scrollTop = 0;
  if (state.error) $(".status.error")?.scrollIntoView({block: "nearest"});
  if (previous === "picker" && state.screen === "sign") $(".khead .link").focus({preventScroll: true});
  resize();
}

// Compact the spacing only when the monitor cannot fit the normal dialog.
// Measuring the monitor avoids shrinking the next page after a short one.
function adaptToDisplay() {
  $("#app").classList.toggle("short", screen.availHeight < 494);
}
window.addEventListener("resize", adaptToDisplay);
$("#min").onclick = () => send("minimize");
$("#close").onclick = () => send("close");
$("#grip").onmousedown = e => { if (!e.button) send("drag"); };
document.addEventListener("keydown", e => {
  if (e.key === "Escape" && !state.busy) {
    e.preventDefault();
    send(["picker", "confirm", "result"].includes(state.screen) ? "back" : "close");
  }
  if (e.ctrlKey && e.code === "KeyO" && !state.demo && !state.busy) {
    e.preventDefault();
    send("open");
  }
});
new ResizeObserver(() => { if (state.screen) resize(); }).observe(content);
window.chrome.webview.addEventListener("message", event => render(event.data));
send("ready");
