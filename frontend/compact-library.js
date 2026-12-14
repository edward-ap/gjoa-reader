import { Panel, Button, TextInput, ReadonlyText } from 'taet-ui';
import { t } from './i18n/i18n.js';

// Application-owned book rows. Gestures never inspect framework row internals.
export class CompactLibrary {
  constructor(panel, { activate, rename, remove, available, isOpen }) {
    Object.assign(this, { panel, activate, rename, remove, available, isOpen });
    this.rows = new Map();
    this.hint = new ReadonlyText({ text: t('library.touchHint'), css: 'reader-compact-hint', width: '100%' });
    this.books = new Panel({ name: 'compactLibraryBooks', css: 'reader-compact-books', width: '100%', scroll: 'auto' });
    panel.add(this.hint, this.books);
    panel.disposables.add(() => { this.cancelGesture(); this.editor = null; this.rows.clear(); this.sourceRows = []; });
    const listen = (target, type, handler, options) => panel.disposables.addEventListener(target, type, handler, options);
    listen(panel.element, 'pointerdown', event => this.pointerDown(event), true);
    listen(document, 'pointermove', event => this.pointerMove(event), { capture: true, passive: false });
    listen(document, 'pointerup', event => this.pointerUp(event), true);
    listen(document, 'pointercancel', () => this.cancelGesture(), true);
    listen(window, 'blur', () => this.cancelGesture());
    listen(panel.element, 'click', event => {
      if (!this.suppressClick || event.detail === 0) return;
      this.suppressClick = false; event.preventDefault(); event.stopImmediatePropagation();
    }, true);
    listen(panel.element, 'contextmenu', event => {
      if (!event.target.closest('input')) event.preventDefault();
    });
    listen(panel.element, 'keydown', event => {
      if (event.target.closest('input')) return;
      const entry = this.at(event.target);
      if (!entry) return;
      if (event.key === 'F2') { event.preventDefault(); this.startRename(entry); }
      if (event.key === 'Delete') { event.preventDefault(); this.reveal(entry); entry.deleteButton.focus(); }
      if (event.key === 'Escape') { event.preventDefault(); this.reveal(null); entry.button.focus(); }
    });
  }
  at(target) { return this.rows.get(target.closest?.('[data-compact-book]')?.dataset.compactBook); }
  setActive(active) {
    this.active = active;
    if (active) this.setRows(this.sourceRows ?? []);
    else { this.cancelInteraction(); this.editor = null; this.books.clear(); this.rows.clear(); }
  }
  setRows(rows) {
    this.sourceRows = rows;
    if (!this.active) return;
    const scrollTop = this.books.element.scrollTop;
    const focusId = this.at(document.activeElement)?.row.id;
    this.cancelInteraction(); this.editor = null; this.books.clear(); this.rows.clear();
    for (const row of rows) {
      const panel = new Panel({ css: 'reader-compact-book', width: '100%' });
      this.books.add(panel); panel.element.dataset.compactBook = row.id;
      const button = new Button({ text: row.name, width: '100%', css: 'reader-compact-book-open',
        onClick: () => { if (this.available() && !this.editor) void this.activate(row); } });
      const deleteButton = new Button({ text: '×', css: 'reader-compact-book-delete', onClick: () => {
        if (this.available() && !this.editor) { this.reveal(null); void this.remove(row); }
      } });
      panel.add(button, deleteButton);
      button.element.title = row.name;
      deleteButton.element.setAttribute('aria-label', t('library.deleteNamed', { name: row.name }));
      const progress = document.createElement('progress');
      progress.className = 'book-progress'; progress.max = 100; progress.value = row.progress;
      progress.setAttribute('aria-label', t('reader.progress')); panel.element.append(progress);
      this.rows.set(row.id, { row, panel, button, deleteButton, progress });
    }
    this.sync();
    this.books.element.scrollTop = scrollTop;
    if (focusId) this.rows.get(focusId)?.button.focus();
  }
  sync() {
    if (this.panel.destroyed) return;
    for (const entry of this.rows.values()) {
      const opened = !!this.isOpen(entry.row.itemId);
      entry.panel.element.classList.toggle('reader-book-open', opened);
      entry.button.element.setAttribute('aria-pressed', String(opened));
      entry.button[this.available() ? 'enable' : 'disable']();
      entry.deleteButton[this.available() && this.revealed === entry ? 'enable' : 'disable']();
    }
  }
  updateProgress(id, value) {
    const row = this.sourceRows?.find(row => row.id === id); if (row) row.progress = value;
    const entry = this.rows.get(id); if (entry) entry.progress.value = value;
  }
  reveal(entry) {
    if (this.revealed) this.revealed.panel.element.classList.remove('reader-delete-revealed');
    this.revealed = entry;
    if (entry) entry.panel.element.classList.add('reader-delete-revealed');
    this.sync();
  }
  cancelGesture() {
    const gesture = this.gesture; this.gesture = null;
    if (!gesture) return;
    clearTimeout(gesture.timer);
    if (gesture.entry.panel.element.hasPointerCapture(gesture.id)) gesture.entry.panel.element.releasePointerCapture(gesture.id);
  }
  cancelInteraction() {
    this.cancelGesture(); this.reveal(null); this.finishRename(false);
  }
  pointerDown(event) {
    this.suppressClick = false;
    if (this.gesture) { this.suppressClick = true; this.cancelGesture(); return; }
    if (!event.isPrimary || event.button !== 0 || this.editor || !this.available()) return;
    const entry = this.at(event.target);
    if (!entry || !entry.button.element.contains(event.target)) return;
    if (this.revealed && this.revealed !== entry) this.reveal(null);
    const gesture = this.gesture = { entry, id: event.pointerId, x: event.clientX, y: event.clientY };
    gesture.timer = setTimeout(() => {
      if (this.gesture !== gesture) return;
      gesture.held = true; this.suppressClick = true; this.startRename(entry);
    }, 550);
  }
  pointerMove(event) {
    const gesture = this.gesture;
    if (!gesture || event.pointerId !== gesture.id || gesture.held) return;
    const dx = event.clientX - gesture.x, dy = event.clientY - gesture.y;
    if (Math.abs(dx) < 10 && Math.abs(dy) < 10) return;
    clearTimeout(gesture.timer); this.suppressClick = true;
    if (!gesture.horizontal && Math.abs(dy) >= Math.abs(dx)) { this.cancelGesture(); return; }
    gesture.horizontal = true;
    gesture.entry.panel.element.setPointerCapture(event.pointerId);
    event.preventDefault();
  }
  pointerUp(event) {
    const gesture = this.gesture;
    if (!gesture || gesture.id !== event.pointerId) return;
    if (gesture.horizontal) {
      const dx = event.clientX - gesture.x;
      if (dx < -48) this.reveal(gesture.entry);
      else if (dx > 24) this.reveal(null);
      this.suppressClick = true;
    }
    this.cancelGesture();
  }
  startRename(entry) {
    if (this.editor || !this.available() || this.panel.destroyed) return;
    this.reveal(null);
    const panel = new Panel({ css: 'reader-compact-rename', width: '100%' });
    entry.panel.add(panel); entry.button.hide();
    const input = new TextInput({ label: t('resource.name'), value: entry.row.name, maxLength: 500, width: '100%' });
    const save = new Button({ text: '✓', onClick: () => { void this.saveRename(); } });
    const cancel = new Button({ text: '×', onClick: () => this.finishRename() });
    panel.add(input, save, cancel);
    save.element.setAttribute('aria-label', t('library.saveName'));
    cancel.element.setAttribute('aria-label', t('common.cancel'));
    const error = new ReadonlyText({ text: '', role: 'status', width: '100%' }); panel.add(error); error.hide();
    this.editor = { entry, panel, input, save, cancel, error, pending: false };
    panel.disposables.addEventListener(panel.element, 'keydown', event => {
      if (event.isComposing) return;
      if (event.key === 'Enter' && event.target === input.getFocusElement()) { event.preventDefault(); void this.saveRename(); }
      if (event.key === 'Escape') { event.preventDefault(); this.finishRename(); }
    });
    input.focus(); input.getFocusElement().select();
  }
  finishRename(focus = true) {
    const editor = this.editor;
    if (!editor || editor.pending) return;
    this.editor = null;
    if (!editor.entry.panel.destroyed) {
      editor.entry.panel.remove(editor.panel); editor.entry.button.show();
      if (focus) editor.entry.button.focus();
    }
  }
  async saveRename() {
    const editor = this.editor;
    if (!editor || editor.pending || !this.available()) return;
    const name = String(editor.input.value.get() ?? '').trim();
    if (!name) { editor.error.setText(t('error.name')); editor.error.show(); return; }
    editor.pending = true; editor.save.disable(); editor.cancel.disable(); editor.input.disable();
    try {
      await this.rename(editor.entry.row, name);
      if (this.panel.destroyed || this.editor !== editor) return;
      editor.pending = false; this.finishRename();
    } catch (error) {
      if (!this.panel.destroyed && this.editor === editor) { editor.error.setText(String(error?.message ?? error)); editor.error.show(); }
    } finally {
      editor.pending = false;
      if (!editor.panel.destroyed) { editor.save.enable(); editor.cancel.enable(); editor.input.enable(); }
    }
  }
}
