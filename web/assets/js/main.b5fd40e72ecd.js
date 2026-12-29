(() => {
  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
  const root = document.documentElement;

  // Theme preference: no flash on load and no trackers.
  const themeToggle = $("#theme-toggle");
  const themeMeta = $("#theme-color");
  const systemTheme = window.matchMedia("(prefers-color-scheme: dark)");
  const applyTheme = (theme, persist = false) => {
    root.dataset.theme = theme;
    root.style.colorScheme = theme;
    if (themeMeta) themeMeta.content = theme === "dark" ? "#0b1220" : "#e3e9ef";
    if (themeToggle) {
      const dark = theme === "dark";
      themeToggle.setAttribute("aria-pressed", String(dark));
      themeToggle.setAttribute("aria-label", dark ? "Activar modo claro" : "Activar modo oscuro");
      themeToggle.title = dark ? "Modo claro" : "Modo oscuro";
    }
    if (persist) {
      try { localStorage.setItem("portix-theme", theme); } catch (_) {}
    }
  };
  applyTheme(root.dataset.theme === "dark" ? "dark" : "light");
  themeToggle?.addEventListener("click", () => {
    applyTheme(root.dataset.theme === "dark" ? "light" : "dark", true);
  });
  systemTheme.addEventListener("change", event => {
    let saved = null;
    try { saved = localStorage.getItem("portix-theme"); } catch (_) {}
    if (!saved) applyTheme(event.matches ? "dark" : "light");
  });

  // Accessible mobile navigation with focus containment and Escape.
  const menuToggle = $("#menu-toggle");
  const mainNav = $("#main-nav");
  const closeMenu = (returnFocus = false) => {
    if (!mainNav || !menuToggle) return;
    mainNav.classList.remove("open");
    menuToggle.setAttribute("aria-expanded", "false");
    menuToggle.setAttribute("aria-label", "Abrir menú");
    if (returnFocus) menuToggle.focus();
  };
  const openMenu = () => {
    if (!mainNav || !menuToggle) return;
    mainNav.classList.add("open");
    menuToggle.setAttribute("aria-expanded", "true");
    menuToggle.setAttribute("aria-label", "Cerrar menú");
    $("a", mainNav)?.focus();
  };
  menuToggle?.addEventListener("click", () => {
    if (menuToggle.getAttribute("aria-expanded") === "true") closeMenu(true);
    else openMenu();
  });
  $$("a", mainNav).forEach(link => link.addEventListener("click", () => closeMenu()));
  document.addEventListener("click", event => {
    if (!mainNav?.classList.contains("open")) return;
    if (!mainNav.contains(event.target) && !menuToggle.contains(event.target)) closeMenu();
  });
  document.addEventListener("keydown", event => {
    if (!mainNav?.classList.contains("open")) return;
    if (event.key === "Escape") {
      event.preventDefault();
      closeMenu(true);
      return;
    }
    if (event.key !== "Tab") return;
    const focusable = [menuToggle, themeToggle, ...$$("a", mainNav)].filter(element => element && element.getClientRects().length && !element.disabled);
    if (!focusable.length) return;
    event.preventDefault();
    const current = focusable.indexOf(document.activeElement);
    const direction = event.shiftKey ? -1 : 1;
    const next = current === -1
      ? (event.shiftKey ? focusable.length - 1 : 0)
      : (current + direction + focusable.length) % focusable.length;
    focusable[next].focus();
  });
  window.addEventListener("resize", () => {
    if (window.innerWidth >= 1024) closeMenu();
  });

  // Architecture tabs: mouse, touch and arrow-key navigation.
  const tabs = $$(".layer-tab");
  const panels = $$(".layer-panel");
  const selectTab = (tab, focus = false) => {
    tabs.forEach(item => {
      const selected = item === tab;
      item.setAttribute("aria-selected", String(selected));
      item.tabIndex = selected ? 0 : -1;
      const panel = document.getElementById(item.getAttribute("aria-controls"));
      if (panel) panel.hidden = !selected;
    });
    if (focus) tab.focus();
  };
  tabs.forEach((tab, index) => {
    tab.addEventListener("click", () => selectTab(tab));
    tab.addEventListener("keydown", event => {
      let next = null;
      if (event.key === "ArrowRight" || event.key === "ArrowDown") next = tabs[(index + 1) % tabs.length];
      if (event.key === "ArrowLeft" || event.key === "ArrowUp") next = tabs[(index - 1 + tabs.length) % tabs.length];
      if (event.key === "Home") next = tabs[0];
      if (event.key === "End") next = tabs[tabs.length - 1];
      if (next) {
        event.preventDefault();
        selectTab(next, true);
      }
    });
  });
  if (tabs.length) selectTab(tabs.find(tab => tab.getAttribute("aria-selected") === "true") || tabs[0]);

  // Real-capture lightbox with keyboard and swipe navigation.
  const galleryItems = $$(".gallery-item");
  const lightbox = $("#lightbox");
  const lightboxImage = $("#lightbox-image");
  const lightboxTitle = $("#lightbox-title");
  const lightboxCount = $("#lightbox-count");
  let galleryIndex = 0;
  let pointerStart = null;
  const showCapture = index => {
    if (!galleryItems.length || !lightboxImage) return;
    galleryIndex = (index + galleryItems.length) % galleryItems.length;
    const item = galleryItems[galleryIndex];
    lightboxImage.src = item.dataset.full;
    lightboxImage.alt = item.dataset.alt || "";
    if (lightboxTitle) lightboxTitle.textContent = item.dataset.title || "Captura de Portix OS";
    if (lightboxCount) lightboxCount.textContent = `${galleryIndex + 1} / ${galleryItems.length}`;
  };
  const openLightbox = index => {
    if (!lightbox || typeof lightbox.showModal !== "function") return;
    showCapture(index);
    lightbox.showModal();
    document.body.classList.add("modal-open");
  };
  const closeLightbox = () => {
    if (lightbox?.open) lightbox.close();
    document.body.classList.remove("modal-open");
  };
  galleryItems.forEach((item, index) => item.addEventListener("click", () => openLightbox(index)));
  $("#lightbox-close")?.addEventListener("click", closeLightbox);
  $("#lightbox-prev")?.addEventListener("click", () => showCapture(galleryIndex - 1));
  $("#lightbox-next")?.addEventListener("click", () => showCapture(galleryIndex + 1));
  lightbox?.addEventListener("close", () => document.body.classList.remove("modal-open"));
  lightbox?.addEventListener("click", event => {
    if (event.target === lightbox) closeLightbox();
  });
  lightbox?.addEventListener("keydown", event => {
    if (event.key === "ArrowLeft") { event.preventDefault(); showCapture(galleryIndex - 1); }
    if (event.key === "ArrowRight") { event.preventDefault(); showCapture(galleryIndex + 1); }
  });
  lightbox?.addEventListener("pointerdown", event => { pointerStart = event.clientX; });
  lightbox?.addEventListener("pointerup", event => {
    if (pointerStart === null) return;
    const distance = event.clientX - pointerStart;
    pointerStart = null;
    if (Math.abs(distance) > 55) showCapture(galleryIndex + (distance < 0 ? 1 : -1));
  });

  // Copy verified hashes and commands, with a local fallback for HTTP previews.
  const copyText = async text => {
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
        return true;
      }
    } catch (_) {}
    let field;
    try {
      field = document.createElement("textarea");
      field.value = text;
      field.setAttribute("readonly", "");
      field.style.position = "fixed";
      field.style.opacity = "0";
      document.body.append(field);
      field.select();
      return document.execCommand("copy");
    } catch (_) {
      return false;
    } finally {
      field?.remove();
    }
  };
  $$("[data-copy]").forEach(button => {
    button.setAttribute("aria-live", "polite");
    button.addEventListener("click", async () => {
      const target = button.dataset.copyTarget ? $(button.dataset.copyTarget) : null;
      const value = target ? target.textContent : button.dataset.copy;
      if (!value) return;
      const copied = await copyText(value);
      const selectionTarget = target || button.closest(".download-card")?.querySelector(".hash-value");
      if (!copied && selectionTarget) {
        const range = document.createRange();
        range.selectNodeContents(selectionTarget);
        const selection = window.getSelection();
        selection?.removeAllRanges();
        selection?.addRange(range);
      }
      const original = button.dataset.originalLabel || button.textContent;
      button.dataset.originalLabel = original;
      button.textContent = copied ? "Copiado" : selectionTarget ? "Texto seleccionado" : "Copia manual";
      button.dataset.copied = String(copied);
      window.setTimeout(() => {
        button.textContent = original;
        button.dataset.copied = "false";
      }, 1800);
    });
  });

  const year = $("#year");
  if (year) year.textContent = new Date().getFullYear();
  const path = window.location.pathname;
  $$(".nav-link").forEach(link => {
    const href = link.getAttribute("href") || "";
    if (href === path || (href !== "/" && path.startsWith(href))) link.setAttribute("aria-current", "page");
  });
})();
