(() => {
  // Invoker commands need Safari 26.2+; older office browsers still open and close dialogs.
  if (!("commandForElement" in HTMLButtonElement.prototype)) {
    document.addEventListener("click", (event) => {
      const button = event.target.closest("button[commandfor]");
      const dialog = button && document.getElementById(button.getAttribute("commandfor"));
      if (!(dialog instanceof HTMLDialogElement)) return;
      const command = button.getAttribute("command");
      if (command === "show-modal") dialog.showModal();
      else if (command === "close") dialog.close();
    });
  }

  // Safari lacks closedby; test the pointer position because the dialog's own padding also targets it.
  if (!("closedBy" in HTMLDialogElement.prototype)) {
    const outside = (event, dialog) => {
      const box = dialog.getBoundingClientRect();
      return event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom;
    };
    for (const dialog of document.querySelectorAll('dialog[closedby="any"]')) {
      let pressedOutside = false;
      dialog.addEventListener("pointerdown", (event) => { pressedOutside = outside(event, dialog); });
      dialog.addEventListener("pointerup", (event) => { if (pressedOutside && outside(event, dialog)) dialog.close(); });
    }
  }

  const search = document.querySelector("[data-user-search]");
  if (!search) return;
  const input = search.querySelector("input");
  const rows = [...document.querySelectorAll("[data-user]")];
  const empty = document.querySelector("[data-user-empty]");
  search.hidden = false;
  input.addEventListener("input", () => {
    const query = input.value.trim().toLocaleLowerCase();
    let shown = 0;
    for (const row of rows) {
      row.hidden = !row.dataset.user.includes(query);
      if (!row.hidden) shown += 1;
    }
    empty.hidden = shown > 0 || rows.length === 0;
  });
})();
