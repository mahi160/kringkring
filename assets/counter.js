(() => {
  function longPress(tile, button) {
    let press;
    let held = false;
    const stop = () => {
      clearTimeout(press?.timer);
      press = undefined;
    };
    button.addEventListener('pointerdown', event => {
      held = false;
      if (event.pointerType !== 'touch' || !event.isPrimary) return;
      stop();
      press = { x: event.clientX, y: event.clientY, timer: setTimeout(() => {
        held = true;
        tile.closest('.counter-grid').querySelector('[data-reveal]')?.removeAttribute('data-reveal');
        tile.setAttribute('data-reveal', '');
      }, 500) };
    });
    button.addEventListener('pointermove', event => {
      if (press && Math.hypot(event.clientX - press.x, event.clientY - press.y) > 10) stop();
    });
    for (const type of ['pointerup', 'pointercancel', 'pointerleave']) button.addEventListener(type, stop);
    button.addEventListener('contextmenu', event => {
      if (press || held) event.preventDefault();
    });
    button.addEventListener('click', event => {
      if (!held || !event.detail) return;
      held = false;
      event.stopImmediatePropagation();
    });
  }

  function enhance() {
    const controls = document.querySelector('#order-controls');
    if (!controls || controls.hasAttribute('data-enhanced')) return;
    const basket = controls.querySelector('#counter-basket');
    const send = basket.querySelector('.order-send');
    const empty = basket.querySelector('[data-basket-empty]');
    const limit = basket.querySelector('[data-basket-limit]');
    const lines = new Map([...basket.querySelectorAll('[data-line]')].map(line => [line.dataset.line, line]));
    const picks = new Map();
    const selectedCount = () => [...lines.values()].filter(line => !line.disabled).length;
    // On phones the basket sits far below the tiles; offer a jump to it until it scrolls into view.
    const jump = controls.querySelector('[data-basket-jump]');
    let basketInView = false;
    const showJump = () => {
      const count = selectedCount();
      jump.querySelector('[data-basket-count]').textContent = String(count);
      jump.hidden = count === 0 || basketInView;
    };
    new IntersectionObserver(([entry]) => {
      basketInView = entry.isIntersecting;
      showJump();
    }).observe(basket);
    const update = () => {
      showJump();
      empty.hidden = selectedCount() > 0;
      send.disabled = !basket.elements.location_id || !empty.hidden;
      limit.hidden = true;
    };
    const select = (key, selected) => {
      const line = lines.get(key);
      picks.get(key).setAttribute('aria-pressed', String(selected));
      line.hidden = !selected;
      line.disabled = !selected;
      update();
    };
    for (const link of controls.querySelectorAll('[data-pick]')) {
      const key = link.dataset.pick;
      const button = document.createElement('button');
      button.type = 'button';
      button.className = link.className;
      button.dataset.pick = key;
      button.append(...link.childNodes);
      button.setAttribute('aria-pressed', String(!lines.get(key).disabled));
      link.replaceWith(button);
      picks.set(key, button);
      const tile = button.closest('[data-tile]');
      if (tile) longPress(tile, button);
      button.addEventListener('click', () => {
        const active = !lines.get(key).disabled;
        if (!active && selectedCount() >= 8) {
          limit.hidden = false;
          return;
        }
        select(key, !active);
        if (key === 'custom' && !active) basket.elements.custom_text.focus();
      });
    }

    const menu = controls.querySelector('.counter-menu');
    const status = menu.querySelector('[data-menu-status]');
    async function visibility(key, hidden) {
      const [kind, id] = key.split('-');
      const tile = picks.get(key).closest('[data-tile]');
      const check = menu.querySelector(`[data-visibility="${key}"]`);
      const remove = tile.querySelector('[data-hide]');
      check.disabled = remove.disabled = true;
      status.textContent = '';
      try {
        const response = await fetch('/employee/menu/visibility', {
          method: 'POST',
          body: new URLSearchParams({ [`${kind}_id`]: id, hidden: String(hidden) }),
        });
        if (response.status !== 204) throw new Error('visibility update');
        if (hidden) {
          select(key, false);
          if (tile.contains(document.activeElement)) {
            const next = [...picks.values()].find(button => button !== picks.get(key) && !button.closest('[hidden]'));
            next.focus();
          }
        }
        tile.hidden = hidden;
        tile.removeAttribute('data-reveal');
        check.checked = !hidden;
      } catch {
        check.checked = !tile.hidden;
        status.textContent = menu.dataset.menuError;
      } finally {
        check.disabled = remove.disabled = false;
      }
    }
    for (const button of menu.querySelectorAll('[data-hide]')) {
      button.hidden = false;
      button.addEventListener('click', () => visibility(button.dataset.hide, true));
    }
    for (const check of menu.querySelectorAll('[data-visibility]')) {
      check.addEventListener('change', () => visibility(check.dataset.visibility, !check.checked));
    }
    menu.querySelector('.counter-edit').hidden = false;
    basket.hidden = false;
    controls.setAttribute('data-enhanced', '');
    update();
  }

  enhance();
  document.addEventListener('htmx:afterSwap', enhance);
})();
