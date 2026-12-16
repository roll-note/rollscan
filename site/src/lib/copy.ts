// A "Copy" button on every block of code inside an element: `{@attach copyButtons(html)}`,
// where `html` is what the element shows, so the buttons come back when it changes.
import type { Attachment } from 'svelte/attachments';

export function copyButtons(_html: string, onCopy?: (pre: HTMLPreElement) => void): Attachment {
	return (root) => {
		for (const pre of root.querySelectorAll<HTMLPreElement>('pre.shiki')) {
			const button = document.createElement('button');
			button.type = 'button';
			button.className = 'copy';
			button.textContent = 'Copy';
			button.addEventListener('click', async () => {
				await navigator.clipboard.writeText(pre.querySelector('code')?.innerText ?? '');
				button.textContent = 'Copied';
				button.dataset.copied = '';
				setTimeout(() => {
					button.textContent = 'Copy';
					delete button.dataset.copied;
				}, 1500);
				onCopy?.(pre);
			});
			pre.append(button);
		}
	};
}
