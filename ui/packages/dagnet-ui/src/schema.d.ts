// Generated from dgn --openapi. Run npm run generate -- --dagnet; do not edit.
export type paths = Record<string, never>;
export type webhooks = Record<string, never>;
export interface components {
    schemas: {
        /**
         * @description Administrator membership and person eligibility share the final-admin invariant.
         * @enum {string}
         */
        AdministratorChange: "grant" | "revoke" | "disable" | "enable";
        ApiErrorBody: {
            cause?: null | components["schemas"]["ErrorCause"];
            code?: null | components["schemas"]["ApiErrorCode"];
            /**
             * Format: uuid
             * @description Existing durable denial audit ID; absent when no decision was recorded.
             */
            decision_id?: string | null;
            error: string;
            /** @description The request body field the refusal names, as a dotted path such as `change.reason_code`. */
            field?: string | null;
            /**
             * Format: uuid
             * @description This request's ID, as the server log and the `x-request-id` header name it.
             */
            request_id?: string | null;
            /**
             * Format: uuid
             * @description The run the refused request addressed.
             */
            run_id?: string | null;
        };
        /**
         * @description Why the server refused a request with a 4xx status other than 401, 403 or 404, whose status already says why and whose body stays minimal.
         * @enum {string}
         */
        ApiErrorCode: "invalid_request" | "malformed_body" | "wrong_shape" | "body_too_large" | "unsupported_media_type" | "conflict" | "not_checking_in" | "unregistered_instance" | "unreadable_snapshot" | "rate_limited" | "release_mismatch" | "other";
        AuthenticationDenial: {
            error: string;
            /** Format: uuid */
            request_id: string;
        };
        /** @enum {string} */
        BuiltinRole: "viewer" | "operator" | "developer" | "admin";
        /**
         * @description Which kind of control database failure an error is; the sentence people read follows from it.
         * @enum {string}
         */
        ControlCauseCase: "name_lookup" | "unreachable" | "login_rejected" | "no_free_connections" | "restarting" | "pool_exhausted" | "locked" | "session_cut_off" | "other";
        /** @description A control database failure as an error response names it: its case and since when it has been failing. */
        ErrorCause: {
            case: components["schemas"]["ControlCauseCase"];
            /** Format: date-time */
            since: string;
        };
        /** @description A role every member of an SSO group holds. */
        GroupRole: {
            group_name: string;
            /** Format: uuid */
            location_id?: string | null;
            role_key: string;
            target?: string | null;
        };
        /** @description A service account with a key that is returned only this once; the store keeps only its hash. */
        IssuedServiceKey: {
            account: components["schemas"]["ServiceAccountSummary"];
            key: string;
        };
        MutationResponse: {
            applied: boolean;
        };
        /** @description A service account to add: its name, what uses it, and its built-in role everywhere. */
        NewServiceAccount: {
            description?: string | null;
            name: string;
            role: components["schemas"]["BuiltinRole"];
        };
        /** @description A role assigned to one person, everywhere or on one location and target. */
        PersonRole: {
            /** Format: uuid */
            assignment_id: string;
            /** Format: uuid */
            location_id?: string | null;
            name: string;
            /** Format: uuid */
            principal_id: string;
            role_key: string;
            target?: string | null;
        };
        /** @description A person as administrators see them: how they sign in, their SSO groups and live sessions. */
        PersonSummary: {
            /**
             * Format: int64
             * @description Unrevoked, unexpired browser and CLI sessions; none while the person is disabled.
             */
            active_sessions: number;
            /** Format: date-time */
            created_at: string;
            /** Format: date-time */
            disabled_at?: string | null;
            /** @description Groups the identity provider reported at the person's last SSO sign-in. */
            groups: string[];
            has_password: boolean;
            /** Format: date-time */
            last_signed_in_at?: string | null;
            name: string;
            /** Format: uuid */
            principal_id: string;
        };
        /** @description A new value for one preference. */
        PreferenceUpdate: {
            value: boolean;
        };
        RoleAssignmentRequest: {
            /** Format: uuid */
            location_id?: string | null;
            /** Format: uuid */
            principal_id: string;
            revoke?: boolean;
            role: components["schemas"]["RoleKey"];
            target?: string | null;
        };
        /** @description Who holds which role where: assigned to people here, or mapped to SSO groups in server config. */
        RoleHoldings: {
            assignments: components["schemas"]["PersonRole"][];
            group_roles: components["schemas"]["GroupRole"][];
        };
        /** @description A built-in role by name, or a custom role a location publishes. */
        RoleKey: components["schemas"]["BuiltinRole"] | string;
        ServiceAccountRole: {
            role: components["schemas"]["BuiltinRole"];
        };
        ServiceAccountState: {
            disabled: boolean;
        };
        /** @description A service account as administrators see it: its role, state and working keys. */
        ServiceAccountSummary: {
            /** Format: date-time */
            created_at: string;
            created_by?: string | null;
            description?: string | null;
            /**
             * Format: date-time
             * @description While set, every key of the account is refused.
             */
            disabled_at?: string | null;
            /** @description Keys that work, or will once the account is enabled: the current key first, then one still in its overlap. */
            keys: components["schemas"]["ServiceKeySummary"][];
            /**
             * Format: date-time
             * @description The newest last use of any of its keys, stopped ones included.
             */
            last_used_at?: string | null;
            name: string;
            /** Format: uuid */
            principal_id: string;
            role?: null | components["schemas"]["BuiltinRole"];
        };
        /**
         * @description How a service account key came to be: issued by the server, or chosen by its owner and imported.
         * @enum {string}
         */
        ServiceKeyOrigin: "issued" | "imported";
        /** @description A rotation: how many minutes the replaced key keeps working, at most a day; none or 0 stops it at once. */
        ServiceKeyRotation: {
            /** Format: int64 */
            overlap_minutes?: number | null;
        };
        /** @description One working key of a service account; never the key itself. */
        ServiceKeySummary: {
            /** Format: date-time */
            created_at: string;
            /** @description Who made it; none when the control-store owner did, with the CLI. */
            created_by?: string | null;
            /**
             * Format: date-time
             * @description When a key replaced by a rotation stops working; none for the current key.
             */
            expires_at?: string | null;
            /** Format: uuid */
            key_id: string;
            /**
             * Format: date-time
             * @description The last request this key authenticated that wasn't refused.
             */
            last_used_at?: string | null;
            origin: components["schemas"]["ServiceKeyOrigin"];
            /** @description The non-secret start of the key. */
            prefix: string;
        };
    };
    responses: never;
    parameters: never;
    requestBodies: never;
    headers: never;
    pathItems: never;
}
export type $defs = Record<string, never>;
export type operations = Record<string, never>;
