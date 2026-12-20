export type Resource<T> = {
	readonly data: T | undefined;
	readonly error: string | null;
	readonly loading: boolean;
	refresh(): void;
};
