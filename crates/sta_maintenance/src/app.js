"use strict";
const key = location.hash.slice(1) || history.state?.session;
history.replaceState({session:key}, "", "/");
let timer, dirty=false, closed=false;
function draft() {
  return Object.fromEntries(["category","title","description","steps","expected","actual","frequency"]
    .map(k => [k, form.elements.namedItem(k).value]));
}
window.addEventListener("pagehide", () => {
  clearTimeout(timer);
  if (!closed) fetch("/leave", {method:"POST",keepalive:true,headers:{"X-Session":key},
    body:JSON.stringify(dirty ? draft() : null)}).catch(()=>{});
});
const el = id => document.getElementById(id);
const form = el("form"), prefs = el("prefs");
function message(text) { el("status").textContent = text; }
window.addEventListener("unhandledrejection", e => {
  message(e.reason.message);
  el("status").scrollIntoView();
});
async function api(route, data = {}) {
  const response = await fetch("/" + route, {method:"POST", headers:{"X-Session":key, "Content-Type":"application/json"}, body:JSON.stringify(data)});
  if (!response.ok) throw Error("The local session ended. Reopen Maintenance.");
  const value = await response.json();
  if (value.error) throw Error(value.error);
  return value;
}
function checks(parent, fields, values) {
  for (const [name, text] of Object.entries(fields)) {
    const label = document.createElement("label"), input = document.createElement("input");
    input.type = "checkbox";
    input.name = name;
    input.checked = !!values[name];
    label.append(input, " " + text);
    el(parent).append(label);
  }
}
function values(node, base = {}) {
  const data = {...base};
  for (const item of node.elements) if (item.name) {
    data[item.name] = item.type === "checkbox" ? item.checked : item.type === "number" ? +item.value : item.value;
  }
  return data;
}
function tab(id) {
  document.querySelectorAll("section").forEach(s => s.hidden = s.id !== id);
  document.querySelectorAll("[data-tab]").forEach(b => b.setAttribute("aria-current", b.dataset.tab === id));
  if (id === "mods") mods("list");
}
let offered;
function engine(status) {
  offered = status.offer;
  el("release").textContent = status.message + "\n" + (status.notes || "");
  el("install").disabled = !status.available;
  el("restore").disabled = !status.rollback;
}
let modOffers = {};
async function mods(action, id) {
  const list = el("catalogue");
  list.textContent = "Reading mod catalogue…";
  let result;
  try {
    result = await api("mods",{action,id,offers:modOffers});
  } catch (error) {
    modOffers = {};
    list.textContent = error.message;
    return;
  }
  modOffers = Object.fromEntries(result.filter(row => row.id).map(row => [row.id,row.offers]));
  list.replaceChildren();
  for (const row of result) {
    const card = document.createElement("article"), info = document.createElement("pre");
    info.textContent = row.detail;
    card.append(info);
    for (const [act,text] of Object.entries(row.actions)) {
      const button = document.createElement("button");
      button.textContent = text;
      button.onclick = () => mods(act,row.id);
      card.append(button);
    }
    list.append(card);
  }
  if (!result.length) list.textContent = "No mod catalogue in this installation.";
}
async function start() {
  const init = await api("init");
  const settings = init.settings;
  message("");
  el("build").textContent = "v" + init.version + " · " + init.build;
  el("current").textContent = "Installed v" + init.version + " · Checking " + settings.channel;
  el("outcome").textContent = init.exit || "Active game session";
  el("quiet").onclick = async () => {
    await api("quiet");
    if (settings.mode !== "manual") prefs.elements.mode.value = "unexpected";
    message("Normal-exit prompts disabled.");
  };
  for (const c of init.categories) form.elements.category.add(new Option(c,c));
  if (["native crash","Rust panic","graphics initialization failure"].includes(init.exit)) form.elements.category.value = "Crash";
  checks("diagnostics", {logs:"Recent engine logs (64 KiB)",extended:"Extend selected logs to 256 KiB",hardware:"Hardware and GPU driver",os:"Operating system",config:"Engine configuration",mods:"Mods and dependencies",profile:"Compatibility profile and match",crash:"Crash details and backtrace",performance:"Performance statistics",picture:"Selected PNG screenshot (ZIP only)"},settings);
  checks("outputs",{zip:"Create local diagnostic ZIP archive",github:"Submit report to GitHub"},settings);
  form.elements.github.disabled = !init.online || !settings.offer;
  if (!init.online) el("warning").prepend("Submission service not configured. ");
  checks("defaults",{logs:"Include logs by default",hardware:"Include hardware by default",config:"Include configuration by default",zip:"Select ZIP by default",offer:"Offer GitHub submission when configured"},settings);
  checks("auto",{check:"Automatically check for updates",download:"Automatically download",install:"Automatically install after normal exit",pin:"Pin installed engine version"},settings);
  checks("mod_auto",{mod_check:"Automatically check opted-in mods",mod_download:"Automatically download compatible updates",mod_install:"Automatically install trusted compatible updates after exit"},settings);
  for (const field of prefs.elements) if (field.name && field.type !== "checkbox") field.value = settings[field.name] ?? "";
  prefs.onsubmit = async e => {
    e.preventDefault();
    const data = values(prefs,settings);
    data.mode ||= null;
    await api("settings",data);
    retention(data.draft_days);
    message("Settings saved. Reopen Maintenance for new defaults.");
    window.scrollTo(0,0);
  };
  document.querySelectorAll("[data-tab]").forEach(b => b.onclick = () => tab(b.dataset.tab));
  if (init.draft) {
    for (const [name,value] of Object.entries(init.draft)) form.elements.namedItem(name).value=value;
    message("Recovered a local draft. Review your selections before sharing.");
  }
  function retention(days) {
    el("draftInfo").textContent = days ? "Local text drafts expire after " + days + " days. Contact, screenshots and submission choices are excluded." : "Local draft recovery is off.";
  }
  retention(settings.draft_days);
  el("discard").onclick = async () => {
    clearTimeout(timer);
    await api("discard");
    dirty=false;
    for(const name of Object.keys(draft())) form.elements.namedItem(name).value="";
    form.reset();
    el("preview").textContent="";
    el("image").removeAttribute("src");
    el("review").hidden=el("image").hidden=el("file").hidden=true;
    message("Draft discarded.");
  };
  el("close").onclick = async () => { clearTimeout(timer); if(dirty) await api("draft",draft()); await api("close"); closed=true; document.body.textContent = "Session closed. You may close this tab."; };
  el("reports").onclick = el("folder").onclick = () => api("open");
  el("copy").onclick = async () => { await navigator.clipboard.writeText(el("path").value); el("result").textContent = "Path copied."; };
  form.oninput = () => {
    dirty=true;
    clearTimeout(timer);
    timer=setTimeout(()=>api("draft",draft()),350);
    el("review").hidden = true;
    el("file").hidden = !form.elements.picture.checked;
    el("image").hidden = true;
  };
  form.onsubmit = async event => {
    event.preventDefault();
    const data = values(form);
    if (data.picture) {
      const file = el("file").files[0];
      if (!file || file.size > 4194304 || file.type !== "image/png") throw Error("Select a PNG up to 4 MiB.");
      const reader = new FileReader();
      await new Promise((resolve,reject) => { reader.onload = resolve; reader.onerror = reject; reader.readAsDataURL(file); });
      el("image").src = reader.result;
      el("image").hidden = false;
      data.screenshot = reader.result.split(",")[1];
    }
    delete data.picture;
    clearTimeout(timer);
    const view = await api("preview",data);
    dirty=false;
    el("preview").textContent = Object.entries(view.local).map(([k,v]) => k + "\n" + v).join("\n\n") +
      (view.issue ? "\n\nPUBLIC GITHUB ISSUE\n" + JSON.stringify(view.issue,null,2) : "");
    el("review").hidden = false;
    el("result").textContent = "";
    el("saved").hidden = true;
    el("approve").hidden = !(data.zip || data.github);
    el("approve").textContent = [data.zip && "Save diagnostic ZIP", data.github && "Submit public issue"].filter(Boolean).join(" and ");
    el("local").hidden = data.zip || !data.github;
    el("review").scrollIntoView();
  };
  async function approve(action) {
    el("approve").disabled = true;
    try {
      const response = await api(action);
      el("result").textContent = [response.path && "Diagnostic ZIP saved.", response.issue?.url,...response.errors].filter(Boolean).join("\n");
      if (response.path) { el("path").value = response.path; el("saved").hidden = false; }
    } finally { el("approve").disabled = false; }
  }
  el("approve").onclick = () => approve("approve");
  el("local").onclick = () => approve("save");
  engine(init.update);
  for (const action of ["check","install","restore"]) el(action).onclick = async () => {
    el("release").textContent = "Working…";
    engine(await api("engine",{action,offer:offered}));
  };
  el("refresh").onclick = () => mods("check");
  el("all").onclick = () => mods("all");
  tab(init.tab);
}
start();
