/** One setting a provider declares. Its value stays in the location's environment and never reaches the server. */
export type ProviderSetting = {
	name: string;
	/** The annotation as written, e.g. `str` or `SecretStr | None`. */
	type: string;
	required: boolean;
	secret: boolean;
	/** The environment variable the setting is read from. */
	env: string;
	description: string | null;
	/** Whether this required secret is unset in the location's environment. */
	missing: boolean;
};

/** A provider declared in project code (an API client, object storage, a chat webhook), as the location published it. */
export type ProviderDeclaration = {
	name: string;
	/** The class as `module.Class`. */
	className: string;
	description: string;
	sourceFile: string;
	settings: ProviderSetting[];
};
