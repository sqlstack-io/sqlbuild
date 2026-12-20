/** `text` in pieces that may break after a joint (`_ . [ / :`), for `<wbr>` between them. */
export function breakable(text: string): string[] {
	return text.split(/(?<=[_.[/:])/);
}
