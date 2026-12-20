export class ApiError extends Error {
	constructor(
		message: string,
		readonly status: number
	) {
		super(message);
		this.name = 'ApiError';
	}
}

/** The server took the run, but reading it back failed: the run is under way, so it isn't a refusal. */
export class RunStartedError extends ApiError {
	constructor(message: string, status: number) {
		super(message, status);
		this.name = 'RunStartedError';
	}
}

/** Nothing changed: these paused sensors would turn on with missed events, and neither the change nor their code says what to do with them. */
export class SensorChoiceNeeded extends ApiError {
	constructor(
		message: string,
		readonly sensors: { id: string; name: string; backlog: { events: number; more: boolean } }[]
	) {
		super(message, 409);
		this.name = 'SensorChoiceNeeded';
	}
}

/** A server or recording without the read, such as the static demo's without node states. */
export function isUnsupported(error: unknown): boolean {
	return error instanceof ApiError && (error.status === 404 || error.status === 405 || error.status === 501);
}

/** The server refused the read or no longer has what it names, so an earlier answer must not stay on screen. */
export function isRefusal(error: unknown): boolean {
	return error instanceof ApiError && (error.status === 403 || error.status === 404);
}
