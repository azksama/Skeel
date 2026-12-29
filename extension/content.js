// An isolated, click-only handoff. No MCP access, network fetch, cookies or storage.
(() => {
  "use strict";
  const ID = "skeel-github-install";
  const lang = navigator.language.toLowerCase();
  const locale = lang.startsWith("zh") ? (/hant|tw|hk|mo/.test(lang) ? "hant" : "hans") : lang.split("-")[0];
  const textByLocale = {
    fr: ["Ajouter à Skeel", "Vérifier dans Skeel", "Ouvrir Skeel…"],
    en: ["Add to Skeel", "Review in Skeel", "Open Skeel…"],
    de: ["Zu Skeel hinzufügen", "In Skeel prüfen", "Skeel öffnen…"],
    hans: ["添加到 Skeel", "在 Skeel 中确认", "打开 Skeel…"],
    hant: ["加入 Skeel", "在 Skeel 中確認", "開啟 Skeel…"],
    ja: ["Skeel に追加", "Skeel で確認", "Skeel を開く…"],
    ko: ["Skeel에 추가", "Skeel에서 확인", "Skeel 열기…"],
  };
  const [label, review, opening] = textByLocale[locale] || textByLocale.en;
  const symbol =
    "M 0.11073 25.9654 L 8.63668 5.48097 L 19.98616 0 L 19.98616 7.41869 L 13.2872 10.57439 Z M 0.22145 26.13149 L 13.2872 13.67474 L 27.46021 7.58478 L 27.23875 15.50173 C 16.27682 19.04498 5.86851 22.58824 0.22145 26.13149 Z M 0 26.46367 C 6.20069 23.75087 22.47751 20.09689 32 18.15917 L 28.78893 26.46367 Z";
  let control, mount, timer, restore;
  function detect() {
    if (location.origin !== "https://github.com") return;
    const tokens = location.pathname.replace(/\/+$/, "").split("/").slice(1);
    const [owner, repo, kind, ref, ...path] = tokens;
    if (!owner || !repo || ![owner, repo].every((p) => /^[\w.-]+$/.test(p))) return;
    if (kind && (!ref || !["tree", "blob"].includes(kind))) return;
    if (kind === "blob" && path.at(-1)?.toLowerCase() !== "skill.md") return;
    // Do not suggest sending a private repo to a public GitHub API.
    if (document.querySelector('meta[name="octolytics-dimension-repository_public"]')?.content === "false")
      return;
    const main = document.querySelector('main, [role="main"]');
    if (!main) return;
    if (kind !== "blob") {
      const prefix = "/" + owner + "/" + repo + "/";
      const hasSkills = [...main.querySelectorAll("a[href]")].some((a) => {
        if (a.origin !== location.origin || !a.pathname.startsWith(prefix)) return false;
        const rest = a.pathname.slice(prefix.length);
        return (
          /^(blob|tree)\/[^/]+\/.*\bSKILL\.md$/i.test(rest) ||
          /^tree\/[^/]+\/(?:.*\/)?\.?skills(?:\/|$)/i.test(rest)
        );
      });
      if (
        !hasSkills &&
        !/(?:^|[-_.])skills?(?:$|[-_.])/i.test(repo) &&
        !path.some((part) => /^\.?skills$/i.test(part))
      )
        return;
    }
    const toolbar =
      main.querySelector('[data-testid="breadcrumbs"]')?.parentElement ||
      main.querySelector(
        '.react-directory-header, [data-testid="file-header"], .file-navigation, .react-code-view-header',
      ) ||
      main.querySelector('[data-testid="repo-header-actions"]') ||
      document.querySelector(
        "#repository-details-container .pagehead-actions, #repository-container-header .pagehead-actions",
      );
    const url = location.origin + "/" + tokens.join("/");
    return { url, toolbar, main };
  }

  function create(url, fallback) {
    const button = document.createElement("a");
    button.id = ID;
    button.className = fallback ? "skeel-floating" : "";
    button.href = "skeel://install?url=" + encodeURIComponent(url);
    button.title = review + " · " + url;
    const svgNS = "http://www.w3.org/2000/svg";
    const icon = document.createElementNS(svgNS, "svg");
    icon.setAttribute("viewBox", "0 0 32 32");
    icon.setAttribute("aria-hidden", "true");
    const path = document.createElementNS(svgNS, "path");
    path.setAttribute("transform", "translate(0 2.77)");
    path.setAttribute("d", symbol);
    icon.append(path);
    const text = document.createElement("span");
    text.textContent = label;
    button.append(icon, text);
    button.addEventListener("click", (event) => {
      if (
        !event.isTrusted ||
        detect()?.url !== url ||
        button.href !== "skeel://install?url=" + encodeURIComponent(url)
      ) {
        event.preventDefault();
        return;
      }
      event.stopPropagation();
      text.textContent = opening;
      clearTimeout(restore);
      restore = setTimeout(() => {
        text.textContent = label;
      }, 2500);
    });
    return button;
  }

  function render() {
    const match = detect();
    const host = match?.toolbar || match?.main;
    if (
      control?.isConnected &&
      host &&
      mount?.parentNode === host &&
      control.href === "skeel://install?url=" + encodeURIComponent(match.url)
    )
      return;
    mount?.remove();
    control = mount = undefined;
    if (!match) return;
    control = create(match.url, !match.toolbar);
    mount = host.tagName === "UL" ? document.createElement("li") : control;
    if (mount !== control) mount.append(control);
    host.append(mount);
  }
  function schedule() {
    if (timer) return;
    timer = setTimeout(() => {
      timer = 0;
      render();
    }, 120);
  }
  new MutationObserver(schedule).observe(document.documentElement, { subtree: true, childList: true });
  for (const event of ["turbo:load", "turbo:render", "pjax:end", "popstate", "pageshow"])
    addEventListener(event, schedule);
  render();
})();
