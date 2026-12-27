// Sin librerías. Sin esto la página se lee completa: acá están copiar, el tema, la grabación y Benteveo manejándola.
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const T = JSON.parse($("#texts")?.textContent ?? "{}");
const root = document.documentElement;
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const dark = () => getComputedStyle(root).colorScheme === "dark" || (root.dataset.theme !== "light" && root.dataset.theme !== "dark" && matchMedia("(prefers-color-scheme: dark)").matches);
const middle = (el) => {
  const r = el.getBoundingClientRect();
  return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
};

// El tema se abre desde el botón: se ve qué lo cambió.
function flip() {
  const to = dark() ? "light" : "dark";
  const set = () => {
    root.dataset.theme = to;
    try {
      localStorage.setItem("theme", to);
    } catch {
      // Sin permiso para guardar: dura lo que dure la página.
    }
  };
  if (calm.matches || !document.startViewTransition) return set();
  const { x, y } = middle($("#theme"));
  const far = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  document.startViewTransition(set).ready.then(
    () => root.animate({ clipPath: [`circle(0 at ${x}px ${y}px)`, `circle(${far}px at ${x}px ${y}px)`] }, { duration: 420, easing: "cubic-bezier(0.77, 0, 0.175, 1)", pseudoElement: "::view-transition-new(root)" }),
    () => {},
  );
}
$("#theme").addEventListener("click", flip);

// Copiar
async function write(el) {
  try {
    await navigator.clipboard.writeText(el.textContent.trim());
    return true;
  } catch {
    getSelection().selectAllChildren(el);
    return false;
  }
}
function copied(button, ok) {
  const live = button.parentElement.querySelector("[role=status]");
  live.textContent = ok ? T.copied : T.copy_failed;
  live.classList.toggle("sr", ok);
  if (!ok) return;
  button.classList.add("on");
  clearTimeout(button.timer);
  button.timer = setTimeout(() => {
    button.classList.remove("on");
    live.textContent = "";
  }, 2400);
}
for (const b of $$("[data-copy]")) b.addEventListener("click", async () => copied(b, await write($(`#${b.dataset.copy}`))));

// La grabación: anda sola mientras se ve, salvo que se pause o se pida menos movimiento.
const film = $(".film video");
if (film) {
  const button = $("#film");
  let mine = calm.matches;
  film.controls = false;
  const show = () => {
    button.classList.toggle("on", !film.paused);
    button.setAttribute("aria-label", film.paused ? T.play : T.pause);
  };
  film.addEventListener("play", show);
  film.addEventListener("pause", show);
  button.addEventListener("click", () => {
    mine = !film.paused;
    if (film.paused) film.play().catch(show);
    else film.pause();
  });
  new IntersectionObserver(([e]) => (e.isIntersecting ? mine || film.play().catch(show) : film.pause()), { threshold: 0.35 }).observe(film);
  show();
}

// Un segundo de verdad: cada barra crece en lo que tarda.
const speed = $("#speed");
if (speed) {
  const bars = $$("[data-ms]", speed).map((d) => {
    const i = document.createElement("i");
    i.style.width = `${d.dataset.ms / 10}%`;
    $("dd", d).append(i);
    return [i, Number(d.dataset.ms)];
  });
  const go = () => calm.matches || bars.forEach(([i, ms]) => i.animate({ transform: ["scaleX(0)", "none"] }, { duration: ms, easing: "linear", delay: 250, fill: "backwards" }));
  $("#again").addEventListener("click", go);
  const seen = new IntersectionObserver(([e]) => e.isIntersecting && (seen.disconnect(), go()), { threshold: 0.6 });
  seen.observe($(".scale", speed));
}

// Pestañas: las secciones ya están en la página; esto las junta.
const tabs = $(".tabs");
if (tabs) {
  const panes = $$(".pane", tabs);
  const list = document.createElement("div");
  list.className = "tablist";
  list.setAttribute("role", "tablist");
  list.setAttribute("aria-label", $(".own h2").textContent);
  const pick = (n, focus) => {
    panes.forEach((p, i) => (p.hidden = i !== n));
    [...list.children].forEach((b, i) => {
      b.setAttribute("aria-selected", i === n);
      b.tabIndex = i === n ? 0 : -1;
      if (focus && i === n) b.focus();
    });
  };
  panes.forEach((p, i) => {
    const b = document.createElement("button");
    Object.assign(b, { type: "button", className: "b", id: `t-${p.id}`, textContent: $("h3", p).textContent });
    b.setAttribute("role", "tab");
    b.setAttribute("aria-controls", p.id);
    p.setAttribute("role", "tabpanel");
    p.setAttribute("aria-labelledby", b.id);
    p.tabIndex = 0;
    b.addEventListener("click", () => pick(i));
    list.append(b);
  });
  list.addEventListener("keydown", (e) => {
    const n = [...list.children].indexOf(document.activeElement);
    const to = { ArrowRight: n + 1, ArrowLeft: n - 1, Home: 0, End: panes.length - 1 }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    pick((to + panes.length) % panes.length, true);
  });
  tabs.classList.add("live");
  tabs.prepend(list);
  pick(0);
}

// Benteveo maneja esta página. Son sus reglas: se ve qué toca, pregunta antes y suelta si movés el mouse.
const bar = $("#bar");
if (bar) {
  const [say, title, text, answers, typed, now, stop] = [".bar-say", "#bar-title", "#bar-text", ".answers", "#bar-typed", "#bar-now", "#bar-stop"].map((s) => $(s, bar));
  const cursor = $("#cursor");
  const label = $("#cursor-label");
  const spot = $("#spot");
  const HALT = Symbol("frenado");
  let job = null;
  let at = { x: 0, y: 0 };

  const status = (s) => (now.textContent = label.textContent = s);
  const answer = (h, p = "", asks = false) => {
    say.hidden = !h;
    title.textContent = h;
    text.textContent = p;
    text.hidden = !p;
    answers.hidden = !asks;
  };
  const frame = () => new Promise(requestAnimationFrame);
  async function rest(me, ms) {
    const until = performance.now() + (calm.matches ? Math.min(ms, 250) : ms);
    do {
      await frame();
      if (me !== job) throw HALT;
    } while (me.held || performance.now() < until);
  }
  const put = ({ x, y }) => {
    at = { x, y };
    cursor.classList.toggle("left", x > innerWidth - 190);
    cursor.classList.toggle("up", y > innerHeight - 60);
    return `translate(${x}px, ${y}px)`;
  };
  async function move(me, el, what) {
    status(what);
    for (let first = true; ; first = false) {
      const to = middle(el);
      const far = Math.hypot(to.x - at.x, to.y - at.y);
      if (!first && far < 4) return;
      const from = `translate(${at.x}px, ${at.y}px)`;
      const ms = calm.matches ? 0 : Math.min(260 + far / 3, 620);
      cursor.style.transform = put(to);
      cursor.animate({ transform: [from, cursor.style.transform] }, { duration: ms, easing: "cubic-bezier(0.22, 0.9, 0.3, 1)" });
      await rest(me, ms + 260);
    }
  }
  async function press(me, el) {
    el.classList.add("pressed");
    if (!calm.matches) $("svg", cursor).animate({ transform: ["none", "scale(0.86)", "none"] }, { duration: 200, easing: "ease" });
    await rest(me, 130);
    el.classList.remove("pressed");
  }
  function mark(el) {
    const r = el.getBoundingClientRect();
    Object.assign(spot.style, { width: `${r.width + 12}px`, height: `${r.height + 12}px`, transform: `translate(${r.left - 6}px, ${r.top - 6}px)` });
    spot.hidden = false;
    if (!calm.matches) spot.animate({ opacity: [0, 1] }, { duration: 200, easing: "ease" });
  }
  // Lo confirma la persona, y nadie más. El foco va al «No».
  const ask = (me, h, p) =>
    new Promise((ok, no) => {
      answer(h, p, true);
      status(T.bar_waiting);
      me.asking = no;
      const done = (yes) => () => {
        me.asking = null;
        answer("");
        ok(yes);
      };
      $("#bar-no").onclick = done(false);
      $("#bar-do").onclick = done(true);
      $("#bar-no").focus({ preventScroll: true });
    });

  const tasks = {
    async theme(me) {
      const b = $("#theme");
      const to = dark() ? "light" : "dark";
      await move(me, b, T.bar_clicking.replace("{x}", T.bar_theme));
      await press(me, b);
      b.click();
      return [T.bar_done, to === "dark" ? T.bar_dark : T.bar_light];
    },
    async stop(me) {
      me.guide = true;
      await move(me, stop, T.bar_here.replace("{x}", T.bar_stop));
      mark(stop);
      answer(T.bar_here.replace("{x}", T.bar_stop), T.bar_how);
      stop.focus({ preventScroll: true });
      await new Promise((_, no) => (me.asking = no));
    },
    async install(me) {
      const b = $(".hero [data-copy]");
      const cmd = $("#cmd");
      await move(me, b, T.bar_clicking.replace("{x}", T.copy));
      if (!(await ask(me, T.bar_confirm, T.bar_confirm_p))) return [T.bar_done, T.bar_refused];
      const ok = await write(cmd);
      status(T.bar_clicking.replace("{x}", T.copy));
      await press(me, b);
      copied(b, ok);
      return [T.bar_done, ok ? T.bar_copied : T.bar_not_copied];
    },
  };

  function end(state, said = "") {
    job?.asking?.(HALT);
    job = null;
    spot.hidden = true;
    bar.classList.remove("free");
    $$(".pressed").forEach((b) => b.classList.remove("pressed"));
    answer(said);
    status(state);
    stop.textContent = T.bar_close;
    setTimeout(() => job || (cursor.hidden = true), 1400);
  }
  function close(back) {
    if (job) end(T.bar_stopped);
    const had = bar.contains(document.activeElement);
    bar.hidden = cursor.hidden = true;
    if (back || had) last?.focus({ preventScroll: true });
  }
  let last;
  async function run(button) {
    if (job) end(T.bar_stopped);
    last = button;
    const me = (job = { since: performance.now(), moved: 0 });
    const words = [...button.querySelectorAll("span")].find((s) => s.offsetParent)?.textContent ?? button.textContent;
    const eye = $("#eye").getBoundingClientRect();
    bar.hidden = false;
    bar.classList.remove("free");
    stop.textContent = T.bar_stop;
    answer("");
    typed.textContent = "";
    status(T.bar_thinking);
    try {
      if (calm.matches) typed.textContent = words;
      else
        for (const c of words) {
          typed.textContent += c;
          await rest(me, 14);
        }
      // Sale del ojo: el de la página si se ve, si no el de la barra.
      cursor.style.transform = put(middle(eye.bottom > 0 && eye.top < innerHeight ? $("#eye") : $(".bar-in svg", bar)));
      cursor.hidden = false;
      if (!calm.matches) cursor.animate({ opacity: [0, 1] }, { duration: 160, easing: "ease" });
      await rest(me, 420);
      const [state, said] = await tasks[button.dataset.try](me);
      if (me !== job) return;
      end(state, said);
      say.focus({ preventScroll: true });
    } catch (e) {
      if (e !== HALT) throw e;
    }
  }
  for (const b of $$("[data-try]")) b.addEventListener("click", () => run(b));

  stop.addEventListener("click", () => {
    if (job?.held) {
      Object.assign(job, { held: false, moved: 0, since: performance.now() });
      bar.classList.remove("free");
      stop.textContent = T.bar_stop;
      status(T.bar_thinking);
    } else if (job) end(T.bar_stopped);
    else close(true);
  });
  $("#bar-close").addEventListener("click", () => close(true));

  // El control se suelta apenas la persona hace algo.
  function release() {
    if (!job || job.held || job.asking || job.guide || performance.now() - job.since < 500) return;
    job.held = true;
    bar.classList.add("free");
    status(T.bar_control);
    stop.textContent = T.bar_continue;
  }
  addEventListener("pointermove", (e) => {
    if (!job || e.pointerType !== "mouse" || performance.now() - job.since < 500) return;
    job.moved += Math.abs(e.movementX) + Math.abs(e.movementY);
    if (job.moved > 30) release();
  }, { passive: true });
  addEventListener("wheel", release, { passive: true });
  addEventListener("touchmove", release, { passive: true });
  addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !bar.hidden) return job ? end(T.bar_stopped) : close(true);
    if (!["Shift", "Control", "Alt", "Meta", "Tab", "Enter", " "].includes(e.key)) release();
  });
  // Terminó y se siguió de largo: la barra se va sola.
  new IntersectionObserver(([e]) => !e.isIntersecting && (!job || job.guide) && !bar.hidden && close(false)).observe($(".hero"));
}
