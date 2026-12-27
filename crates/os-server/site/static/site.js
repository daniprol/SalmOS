// Comfort for the website. Every page can be read and used without it.
{
  const all = (what, inside = document) => [...inside.querySelectorAll(what)];
  const make = (tag, about) => Object.assign(document.createElement(tag), about);

  // The film. It comes when it is nearly on the screen, as one piece, because Safari plays nothing else from every server.
  const film = async (screen) => {
    const hold = screen.querySelector(".hold");
    const list = screen.parentElement.querySelector(".steps");
    const steps = all("button", list);
    const small = matchMedia("(max-width: 700px)").matches;
    const video = make("video", { muted: true, loop: true, playsInline: true });
    video.setAttribute("aria-hidden", "true");
    try {
      const answer = await fetch(`/static/${small ? "film-square" : "film"}.mp4`);
      if (!answer.ok) return;
      video.src = URL.createObjectURL(await answer.blob());
    } catch {
      return; // The picture stays.
    }
    let wanted = !matchMedia("(prefers-reduced-motion: reduce)").matches;
    const run = () => (wanted ? video.play().catch(() => { wanted = false; say(); }) : video.pause());
    const say = () => { hold.textContent = wanted ? "Pause" : "Play the film"; hold.classList.toggle("on", !wanted); };
    const mark = () => {
      const now = steps.findLast((step) => Number(step.dataset.at) <= video.currentTime + .05);
      if (video.currentTime || !video.paused) steps.forEach((step) => step.toggleAttribute("aria-current", step === now));
    };
    hold.onclick = () => { wanted = !wanted; show(); say(); run(); };
    steps.forEach((step) => { step.onclick = () => { show(); video.currentTime = Number(step.dataset.at); mark(); }; });
    video.ontimeupdate = mark;
    // Until it plays, the picture is there, and not an empty screen.
    const show = () => { if (!video.isConnected) screen.insertBefore(video, hold); };
    if (wanted) show();
    hold.hidden = list.hidden = false;
    steps[0].toggleAttribute("aria-current", true);
    say();
    new IntersectionObserver(([seen]) => (seen.isIntersecting ? run() : video.pause()), { threshold: .2 }).observe(screen);
  };
  for (const screen of all("[data-film]")) {
    const near = new IntersectionObserver(([seen]) => { if (seen.isIntersecting) { near.disconnect(); film(screen); } }, { rootMargin: "600px" });
    near.observe(screen);
  }

  // The system of this computer comes first.
  const windows = /Win/.test(navigator.platform);
  const desktop = windows || (/Linux/.test(navigator.platform) && !/Android/.test(navigator.userAgent));
  all(".systems").forEach((it) => it.classList.toggle("windows", windows));
  if (desktop) all("[data-for-system]").forEach((it) => { it.textContent = `Download for ${windows ? "Windows" : "Linux"}`; });

  for (const button of all("[data-copy]")) {
    button.hidden = !navigator.clipboard;
    button.onclick = async () => {
      await navigator.clipboard.writeText(button.previousElementSibling.textContent);
      button.textContent = "Copied";
      setTimeout(() => { button.textContent = "Copy"; }, 1600);
    };
  }

  // Results while somebody types: the page that the form would open, without the rest of it.
  for (const form of all("[data-live]")) {
    const input = form.elements.words;
    const found = document.getElementById("found");
    const first = input.value ? null : found.innerHTML;
    let turn = 0, pause;
    const look = async () => {
      const mine = ++turn;
      const words = input.value.trim();
      const address = words ? `/agora?words=${encodeURIComponent(words)}` : "/agora";
      let html = first;
      if (words || first === null) {
        const answer = await fetch(address).catch(() => null);
        const text = answer && await answer.text();
        if (mine !== turn || !text) return;
        html = new DOMParser().parseFromString(text, "text/html").getElementById("found")?.innerHTML;
        if (html === undefined) return;
      }
      found.innerHTML = html;
      all(".inside").forEach((it) => { it.hidden = !!words; });
      history.replaceState(null, "", words ? address : location.pathname + (first === null ? "" : start));
    };
    const start = location.search;
    input.oninput = () => { clearTimeout(pause); pause = setTimeout(look, 200); };
  }

  // The picture of an app, when its repository has one.
  for (const place of all("[data-picture]")) {
    const picture = make("img", { alt: `${place.dataset.name}, open in SalmOS` });
    picture.onload = () => place.replaceChildren(picture);
    picture.src = place.dataset.picture;
  }
}
