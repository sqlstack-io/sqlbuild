// Clicking a docs screenshot opens it full size in a dialog; a click anywhere or Escape closes it.
let dialog: HTMLDialogElement | undefined;

function zoomDialog(): HTMLDialogElement {
	if (dialog) return dialog;
	dialog = document.createElement('dialog');
	dialog.className = 'sqb-zoom';
	dialog.setAttribute('aria-label', 'Enlarged screenshot');
	dialog.append(document.createElement('img'));
	dialog.addEventListener('click', () => dialog?.close());
	document.body.append(dialog);
	return dialog;
}

document.addEventListener('click', (event) => {
	const image = (event.target as Element | null)?.closest<HTMLImageElement>('.sqb-frame img');
	if (!image || image.closest('a')) return;
	const zoom = zoomDialog();
	const enlarged = zoom.querySelector('img')!;
	enlarged.src = image.currentSrc || image.src;
	enlarged.alt = image.alt;
	zoom.showModal();
});
