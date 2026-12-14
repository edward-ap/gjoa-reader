import { Panel, ReadonlyText, SelectInput, NumberInput, Button } from 'taet-ui';
import { Dialog } from 'taet-ui/experimental';
import { t, denseText } from './i18n/i18n.js';

export const publishingPresets = Object.freeze({
  computer: Object.freeze({ width: 800, height: 1120 }),
  tablet: Object.freeze({ width: 640, height: 896 }),
  phone: Object.freeze({ width: 360, height: 720 }),
});
export function publishingProfile(formFactor, width, height, fontSize) {
  const size = publishingPresets[formFactor] ?? { width, height };
  const profile = { formFactor, ...size, fontSize };
  if (!['computer', 'tablet', 'phone', 'custom'].includes(formFactor)
      || !Number.isInteger(profile.width) || profile.width < 320 || profile.width > 1600
      || !Number.isInteger(profile.height) || profile.height < 480 || profile.height > 2400
      || !Number.isInteger(fontSize) || fontSize < 14 || fontSize > 30) throw Error(t('publishing.invalid'));
  return profile;
}

export async function publishingSetup(owner, workspace, save) {
  const content = new Panel({ width: '100%', css: 'publishing-setup-content' });
  let pending = false, accepted = false, format, width, height, font, error;
  const controls = [];
  const accept = new Button({ text: t('publishing.continue'), onClick: async () => {
    if (pending) return;
    try {
      const profile = publishingProfile(format.value.get(), width.value.get(), height.value.get(), font.value.get());
      pending = true; accept.disable(); controls.forEach(control => control.disable()); error.hide();
      await save(profile);
      if (owner.destroyed || dialog.destroyed) return;
      accepted = true; dialog.close('ok');
    } catch (failure) {
      if (!error.destroyed) { error.setText(String(failure?.message ?? failure)); error.show(); }
    } finally {
      pending = false;
      if (!accept.destroyed) { accept.enable(); controls.forEach(control => control.enable()); }
    }
  } });
  const dialog = new Dialog({ title: t('publishing.title'), translate: denseText, width: 510,
    className: 'publishing-setup-dialog', content, destroyContent: true, buttons: [accept],
    closeable: false, closeOnEscape: false, closeOnOutsideClick: false, draggable: false });
  dialog.disposables.add(() => accept.destroy());
  owner.owner.disposables.add(() => dialog.destroy());
  dialog.events.on('beforeClose', event => { if (!accepted) event.cancel = true; });
  owner.dialog = dialog;
  const result = dialog.showModal();
  try {
    content.add(new ReadonlyText({ text: t('publishing.intro'), width: '100%' }));
    format = new SelectInput({ label: t('publishing.format'), labelWidth: 130, width: '100%', searchable: false });
    content.add(format);
    format.data.parse(['computer', 'tablet', 'phone', 'custom'].map(id => ({ id, text: t(`publishing.${id}`) })));
    format.value.set('computer');
    const dimensions = new Panel({ width: '100%', css: 'publishing-dimensions' });
    const number = (label, value, min, max) => new NumberInput({ label, labelWidth: 130, width: '100%', value, min, max, step: 1, isInteger: true, clamp: false, allowWheel: false });
    const bounds = workspace.element.getBoundingClientRect();
    width = number(t('publishing.width'), Math.max(320, Math.min(1600, Math.round(bounds.width))), 320, 1600);
    height = number(t('publishing.height'), Math.max(480, Math.min(2400, Math.round(bounds.height))), 480, 2400);
    content.add(dimensions); dimensions.add(width, height);
    font = number(t('publishing.fontSize'), 19, 14, 30); content.add(font);
    const preview = new Panel({ width: '100%', css: 'publishing-preview' }); content.add(preview);
    const summary = new ReadonlyText({ text: '', width: '100%', css: 'publishing-summary' }); content.add(summary);
    content.add(new ReadonlyText({ text: t('publishing.fixed'), width: '100%', css: 'publishing-explanation' }));
    error = new ReadonlyText({ text: '', role: 'alert', width: '100%', css: 'library-message' }); content.add(error);
    controls.push(format, width, height, font);
    const canvas = document.createElement('canvas'); canvas.width = 300; canvas.height = 180;
    canvas.setAttribute('role', 'img'); preview.element.append(canvas);
    function update() {
      const custom = format.value.get() === 'custom';
      if (custom) dimensions.show(); else dimensions.hide();
      let profile;
      try { profile = publishingProfile(format.value.get(), width.value.get(), height.value.get(), font.value.get()); }
      catch { summary.setText(t('publishing.invalid')); return; }
      summary.setText(t('publishing.summary', { width: profile.width, height: profile.height, size: profile.fontSize }));
      canvas.setAttribute('aria-label', t('publishing.proportions', { width: profile.width, height: profile.height }));
      const ctx = canvas.getContext('2d'), scale = Math.min(260 / profile.width, 164 / profile.height);
      const w = profile.width * scale, h = profile.height * scale, x = (300 - w) / 2, y = (180 - h) / 2;
      ctx.clearRect(0, 0, 300, 180); ctx.fillStyle = '#fffaf0'; ctx.fillRect(x, y, w, h);
      ctx.strokeStyle = '#8b8173'; ctx.strokeRect(x, y, w, h);
      const margin = w * .09, step = profile.fontSize * 28 / 19 * scale;
      ctx.fillStyle = '#58544c';
      for (let line = y + h * .1; line < y + h * .9; line += step) ctx.fillRect(x + margin, line, w - 2 * margin, Math.max(.7, profile.fontSize * scale * .15));
      dialog.reposition();
    }
    for (const control of controls) dialog.disposables.add(control.events.on('change', update));
    error.hide(); update(); format.focus();
    return await result;
  } finally { if (owner.dialog === dialog) owner.dialog = null; dialog.destroy(); }
}
