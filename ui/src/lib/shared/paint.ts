/**
 * Resolves once the browser has painted its next frame, so work started then leaves the frame the current task
 * draws to reach the screen first. A hidden page paints no frames, so it also resolves after a short wait.
 */
export function afterPaint(): Promise<void> {
	return new Promise((resolve) => {
		requestAnimationFrame(() => setTimeout(resolve, 0));
		setTimeout(resolve, 200);
	});
}
