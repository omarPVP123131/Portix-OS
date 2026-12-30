(() => {
  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
  const menuToggle = $('#menu-toggle');
  const mainNav = $('#main-nav');
  const closeMenu = (returnFocus = false) => {
    if (!mainNav || !menuToggle) return;
    mainNav.classList.remove('open');
    document.body.classList.remove('menu-open');
    navBackdrop?.classList.remove('show');
    menuToggle.setAttribute('aria-expanded', 'false');
    menuToggle.setAttribute('aria-label', 'Abrir menú');
    if (returnFocus) menuToggle.focus();
  };
  const navBackdrop = document.createElement('div');
  navBackdrop.className = 'nav-backdrop';
  navBackdrop.addEventListener('click', () => closeMenu());
  $('.site-header')?.append(navBackdrop);
  menuToggle?.addEventListener('click', () => {
    const open = !mainNav.classList.contains('open');
    mainNav.classList.toggle('open', open);
    document.body.classList.toggle('menu-open', open);
    navBackdrop.classList.toggle('show', open);
    menuToggle.setAttribute('aria-expanded', String(open));
    menuToggle.setAttribute('aria-label', open ? 'Cerrar menú' : 'Abrir menú');
    if (open) $('a', mainNav)?.focus();
  });
  $$('a', mainNav).forEach(link => link.addEventListener('click', () => closeMenu()));
  document.addEventListener('click', event => {
    if (mainNav?.classList.contains('open') && !mainNav.contains(event.target) && !menuToggle.contains(event.target)) closeMenu();
  });
  document.addEventListener('keydown', event => {
    if (!mainNav?.classList.contains('open')) return;
    if (event.key === 'Escape') { event.preventDefault(); closeMenu(true); return; }
    if (event.key !== 'Tab') return;
    const focusable = [menuToggle, ...$$('a', mainNav)].filter(el => el.getClientRects().length);
    if (!focusable.length) return;
    event.preventDefault();
    const current = focusable.indexOf(document.activeElement);
    const direction = event.shiftKey ? -1 : 1;
    const next = current === -1 ? (event.shiftKey ? focusable.length - 1 : 0) : (current + direction + focusable.length) % focusable.length;
    focusable[next].focus();
  });
  window.addEventListener('resize', () => { if (window.innerWidth > 800) closeMenu(); });

  const basePath = document.body.dataset.basePath || '';
  const normalizedPath = value => {
    const url = new URL(value, window.location.href);
    let path = url.pathname;
    if (basePath && path.startsWith(basePath)) path = path.slice(basePath.length) || '/';
    return path.replace(/\/+$/, '') || '/';
  };
  const currentPath = normalizedPath(window.location.href);
  const navLinks = $$('a', mainNav);
  navLinks.forEach(link => {
    const href = link.getAttribute('href') || '';
    if (!href.startsWith('/#') && normalizedPath(href) === currentPath) link.setAttribute('aria-current', 'page');
    else link.removeAttribute('aria-current');
  });

  const layerCopy = {
    boot: 'Cargador propio: BIOS usa dos etapas NASM; UEFI carga BOOTX64.EFI.',
    kernel: 'Núcleo Rust no_std con memoria, procesos, VFS y red; la arquitectura es híbrida Ring 0/Ring 3.',
    abi: `Inventario documentado: ${document.body.dataset.translated || '195'} llamadas Linux x86-64 traducidas y ${document.body.dataset.untranslated || '180'} sin traducir.`,
    desktop: 'El escritorio propio (portix-wm) se abre al arrancar; la consola de texto queda detrás con Ctrl+Alt+F2.',
    user: 'GNU bash, nano, coreutils y programas de Linux entran por la capa de compatibilidad.'
  };
  const layerButtons = $$('.layer');
  const selectLayer = (button, focus = false) => {
    layerButtons.forEach(item => {
      const active = item === button;
      item.classList.toggle('active', active);
      item.setAttribute('aria-selected', String(active));
      item.tabIndex = active ? 0 : -1;
    });
    const detail = $('#layer-detail p');
    if (detail) { detail.textContent = layerCopy[button.dataset.layer] || layerCopy.boot; const panel = $('#layer-detail'); if (panel) { panel.classList.remove('swap'); void panel.offsetWidth; panel.classList.add('swap'); } }
    if (focus) button.focus();
  };
  layerButtons.forEach((button, index) => {
    button.addEventListener('click', () => selectLayer(button));
    button.addEventListener('keydown', event => {
      let next = null;
      if (event.key === 'ArrowRight' || event.key === 'ArrowDown') next = (index + 1) % layerButtons.length;
      if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') next = (index - 1 + layerButtons.length) % layerButtons.length;
      if (event.key === 'Home') next = 0;
      if (event.key === 'End') next = layerButtons.length - 1;
      if (next !== null) { event.preventDefault(); selectLayer(layerButtons[next], true); }
    });
  });

  const modal = $('#demo-modal');
  const closeDemo = $('#close-demo');
  const modalMainImage = $('#modal-main-image');
  const galleryButtons = $$('.gallery-thumb');
  let lastFocused = null;
  const selectGallery = index => {
    if (!galleryButtons.length) return;
    const current = Math.max(0, galleryButtons.findIndex(button => button.classList.contains('active')));
    galleryButtons[(current + index + galleryButtons.length) % galleryButtons.length]?.click();
  };
  galleryButtons.forEach((button, index) => {
    button.addEventListener('click', () => {
      if (!modalMainImage) return;
      modalMainImage.src = button.dataset.image;
      modalMainImage.alt = button.dataset.alt || '';
      galleryButtons.forEach((item, itemIndex) => {
        item.classList.toggle('active', item === button);
        item.setAttribute('aria-pressed', String(item === button));
      });
      const count = $('#gallery-count');
      if (count) count.textContent = `${index + 1} / ${galleryButtons.length} · ${document.body.dataset.devVersion || '2.2.0-alpha.19'}`;
    });
  });
  function openModal() {
    if (!modal || !$('#modal-window')) return;
    lastFocused = document.activeElement;
    $$('header, main, footer').forEach(region => { region.inert = true; });
    modal.hidden = false;
    document.body.classList.add('modal-open');
    closeDemo?.focus();
  }
  function closeModal() {
    if (!modal) return;
    modal.hidden = true;
    $$('header, main, footer').forEach(region => { region.inert = false; });
    document.body.classList.remove('modal-open');
    lastFocused?.focus();
  }
  $$('[data-open-demo]').forEach(el => el.addEventListener('click', openModal));
  closeDemo?.addEventListener('click', closeModal);
  $('#modal-prev')?.addEventListener('click', () => selectGallery(-1));
  $('#modal-next')?.addEventListener('click', () => selectGallery(1));
  $('[data-close-modal]')?.addEventListener('click', closeModal);
  document.addEventListener('keydown', event => {
    if (!modal || modal.hidden) return;
    if (event.key === 'Escape') { event.preventDefault(); closeModal(); return; }
    if (event.key === 'ArrowRight') { event.preventDefault(); selectGallery(1); return; }
    if (event.key === 'ArrowLeft') { event.preventDefault(); selectGallery(-1); return; }
    if (event.key !== 'Tab') return;
    const focusable = $$('button, a[href], input, select, textarea, [tabindex]:not([tabindex="-1"])', modal).filter(el => !el.disabled && el.getClientRects().length);
    if (!focusable.length) return;
    const first = focusable[0];
    const last = focusable[focusable.length - 1];
    if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last.focus(); }
    else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first.focus(); }
  });
  let galleryPointerStart = null;
  modal?.addEventListener('pointerdown', event => { galleryPointerStart = event.clientX; });
  modal?.addEventListener('pointerup', event => {
    if (galleryPointerStart === null) return;
    const distance = event.clientX - galleryPointerStart;
    galleryPointerStart = null;
    if (Math.abs(distance) > 55) selectGallery(distance < 0 ? 1 : -1);
  });

  const copyStaticValue = async value => {
    try { if (navigator.clipboard?.writeText) { await navigator.clipboard.writeText(value); return true; } } catch (_) {}
    let field;
    try {
      field = document.createElement('textarea');
      field.value = value;
      field.setAttribute('readonly', '');
      field.style.position = 'fixed';
      field.style.opacity = '0';
      document.body.append(field);
      field.select();
      return document.execCommand('copy');
    } catch (_) { return false; }
    finally { field?.remove(); }
  };
  $$('[data-copy], [data-copy-target]').forEach(button => {
    button.setAttribute('aria-live', 'polite');
    button.addEventListener('click', async () => {
      const target = button.dataset.copyTarget ? $(button.dataset.copyTarget) : null;
      const value = target ? target.textContent : button.dataset.copy;
      if (!value) return;
      const copied = await copyStaticValue(value);
      const original = button.dataset.originalLabel || button.textContent;
      button.dataset.originalLabel = original;
      button.textContent = copied ? 'Copiado' : 'Selecciona y copia';
      if (!copied && target) {
        const range = document.createRange();
        range.selectNodeContents(target);
        const selection = window.getSelection();
        selection?.removeAllRanges();
        selection?.addRange(range);
      }
      window.setTimeout(() => { button.textContent = original; }, 1800);
    });
  });

  const progress = $('#scroll-progress');
  const siteHeader = $('.site-header');
  const heroVisual = $('.hero-visual');
  const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)');
  let scrollQueued = false;
  const updateScrollEffects = () => {
    const top = window.scrollY || document.documentElement.scrollTop;
    const max = document.documentElement.scrollHeight - window.innerHeight;
    if (progress) progress.style.transform = `scaleX(${max > 0 ? Math.min(top / max, 1) : 0})`;
    if (siteHeader) siteHeader.classList.toggle('scrolled', top > 8);
    if (heroVisual) heroVisual.style.setProperty('--parallax', `${!reduceMotion.matches && window.innerWidth > 800 ? Math.min(top * 0.055, 28) : 0}px`);
    scrollQueued = false;
  };
  window.addEventListener('scroll', () => { if (!scrollQueued) { window.requestAnimationFrame(updateScrollEffects); scrollQueued = true; } }, { passive: true });
  window.addEventListener('resize', updateScrollEffects);
  updateScrollEffects();
  $$('.faq-list details').forEach(det => {
    const panel = det.querySelector('.faq-panel');
    const summary = det.querySelector('summary');
    if (!panel || !summary) return;
    summary.addEventListener('click', event => {
      event.preventDefault();
      const wasOpen = det.open;
      $$('.faq-list details[open]').forEach(other => {
        if (other !== det) { other.open = false; const p = other.querySelector('.faq-panel'); if (p) p.style.height = ''; }
      });
      if (reduceMotion.matches) { det.open = !wasOpen; panel.style.height = ''; return; }
      if (wasOpen) {
        panel.style.height = panel.offsetHeight + 'px';
        requestAnimationFrame(() => { panel.style.height = '0px'; });
        panel.addEventListener('transitionend', function done() { panel.removeEventListener('transitionend', done); det.open = false; panel.style.height = ''; });
      } else {
        det.open = true;
        panel.style.height = '0px';
        requestAnimationFrame(() => { panel.style.height = panel.scrollHeight + 'px'; });
        panel.addEventListener('transitionend', function done(e) { if (e.propertyName !== 'height') return; panel.removeEventListener('transitionend', done); panel.style.height = ''; });
      }
    });
  });
  const toTop = document.createElement('button');
  toTop.type = 'button';
  toTop.className = 'to-top';
  toTop.setAttribute('aria-label', 'Volver arriba');
  toTop.textContent = '\u2191';
  document.body.append(toTop);
  toTop.addEventListener('click', () => window.scrollTo({ top: 0, behavior: reduceMotion.matches ? 'auto' : 'smooth' }));
  const updateToTop = () => toTop.classList.toggle('visible', (window.scrollY || 0) > 600);
  window.addEventListener('scroll', updateToTop, { passive: true });
  updateToTop();
  const year = $('#year');
  if (year) year.textContent = new Date().getFullYear();
})();
