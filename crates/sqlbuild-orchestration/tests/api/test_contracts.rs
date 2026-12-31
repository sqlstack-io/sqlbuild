//! HTTP contracts compiled within the API owner.

#[path = "anonymous_republish/helpers.rs"]
pub(crate) mod anonymous_republish_helpers;
#[path = "anonymous_run_reads/helpers.rs"]
mod anonymous_run_reads_helpers;
#[path = "changes/helpers.rs"]
pub(crate) mod changes_helpers;
#[path = "check_lists/helpers.rs"]
mod check_list_helpers;
#[path = "denials/helpers.rs"]
pub(crate) mod denials_helpers;
#[path = "fingerprint_reads/helpers.rs"]
mod fingerprint_reads_helpers;
#[path = "helpers.rs"]
pub(crate) mod helpers;
#[path = "newer_server/helpers.rs"]
mod newer_server_helpers;
#[path = "node_sql/helpers.rs"]
mod node_sql_helpers;
#[path = "node_states/helpers.rs"]
mod node_states_helpers;
#[path = "node_status/helpers.rs"]
mod node_status_helpers;
#[path = "oidc/helpers.rs"]
mod oidc_helpers;
#[path = "oidc/test_types.rs"]
mod oidc_test_types;
#[path = "output/helpers.rs"]
mod output_helpers;
#[path = "page_reads/helpers.rs"]
mod page_reads_helpers;
#[path = "password_people/helpers.rs"]
mod password_people_helpers;
#[path = "person_sessions/helpers.rs"]
mod person_sessions_helpers;
#[path = "person_sessions/test_types.rs"]
mod person_sessions_test_types;
#[path = "plans/helpers.rs"]
mod plans_helpers;
#[path = "proxy_provisioning/helpers.rs"]
mod proxy_provisioning_helpers;
#[path = "recall_delivery/helpers.rs"]
pub(crate) mod recall_delivery_helpers;
#[path = "recall/helpers.rs"]
mod recall_helpers;
#[path = "republish_load/helpers.rs"]
mod republish_load_helpers;
#[path = "server_requests/helpers.rs"]
mod server_requests_helpers;
#[path = "service_accounts/helpers.rs"]
mod service_accounts_helpers;
#[path = "state_history/helpers.rs"]
pub(crate) mod state_history_helpers;
#[path = "statement_counts/helpers.rs"]
mod statement_counts_helpers;
#[path = "statistics/eligibility/helpers.rs"]
mod statistics_eligibility;
#[path = "statistics/helpers.rs"]
mod statistics_helpers;
#[path = "statistics/retention/helpers.rs"]
mod statistics_retention;
#[path = "test_acknowledgements.rs"]
mod test_acknowledgements;
#[path = "test_anonymous_republish.rs"]
mod test_anonymous_republish;
#[path = "test_anonymous_run_reads.rs"]
mod test_anonymous_run_reads;
#[path = "test_attention_acknowledgements.rs"]
mod test_attention_acknowledgements;
#[path = "test_catalog_reads.rs"]
mod test_catalog_reads;
#[path = "test_change_relay.rs"]
mod test_change_relay;
#[path = "test_changes.rs"]
mod test_changes;
#[path = "test_check_list_cache.rs"]
mod test_check_list_cache;
#[path = "test_checks.rs"]
mod test_checks;
#[path = "test_cli_login.rs"]
mod test_cli_login;
#[path = "test_column_lineage.rs"]
mod test_column_lineage;
#[path = "test_compression.rs"]
mod test_compression;
#[path = "test_contract.rs"]
mod test_contract;
#[path = "test_cost_selection.rs"]
mod test_cost_selection;
#[path = "test_custom_roles.rs"]
mod test_custom_roles;
#[path = "test_declaration_sources.rs"]
mod test_declaration_sources;
#[path = "test_denials.rs"]
mod test_denials;
#[path = "test_development.rs"]
mod test_development;
#[path = "test_development_hosts.rs"]
mod test_development_hosts;
#[path = "test_external_sessions.rs"]
mod test_external_sessions;
#[path = "test_group_freezes.rs"]
mod test_group_freezes;
#[path = "test_ingestion_turns.rs"]
mod test_ingestion_turns;
#[path = "test_job_plans.rs"]
mod test_job_plans;
#[path = "test_location_health.rs"]
mod test_location_health;
#[path = "test_location_health_feed.rs"]
mod test_location_health_feed;
#[path = "test_location_work.rs"]
mod test_location_work;
#[path = "test_maintenance.rs"]
mod test_maintenance;
#[path = "test_microbatch_coverage.rs"]
mod test_microbatch_coverage;
#[path = "test_nav_counts.rs"]
mod test_nav_counts;
#[path = "test_newer_server.rs"]
mod test_newer_server;
#[path = "test_node_states.rs"]
mod test_node_states;
#[path = "test_oidc.rs"]
mod test_oidc;
#[path = "test_oidc_groups.rs"]
mod test_oidc_groups;
#[path = "test_page_reads.rs"]
mod test_page_reads;
#[path = "test_password_people.rs"]
mod test_password_people;
#[path = "test_passwords.rs"]
mod test_passwords;
#[path = "test_person_live.rs"]
mod test_person_live;
#[path = "test_person_location_work.rs"]
mod test_person_location_work;
#[path = "test_person_plans.rs"]
mod test_person_plans;
#[path = "test_person_sessions.rs"]
mod test_person_sessions;
#[path = "test_plan_abandonment.rs"]
mod test_plan_abandonment;
#[path = "test_plan_queue.rs"]
mod test_plan_queue;
#[path = "test_plan_replacement.rs"]
mod test_plan_replacement;
#[path = "test_providers.rs"]
mod test_providers;
#[path = "test_proxy.rs"]
mod test_proxy;
#[path = "test_proxy_hosts.rs"]
mod test_proxy_hosts;
#[path = "test_proxy_provisioning.rs"]
mod test_proxy_provisioning;
#[path = "test_publish_encoding.rs"]
mod test_publish_encoding;
#[path = "test_read_statement_counts.rs"]
mod test_read_statement_counts;
#[path = "test_read_transactions.rs"]
mod test_read_transactions;
#[path = "test_reads.rs"]
mod test_reads;
#[path = "test_recall_delivery.rs"]
mod test_recall_delivery;
#[path = "test_release_handshake.rs"]
mod test_release_handshake;
#[path = "test_republish.rs"]
mod test_republish;
#[path = "test_republish_load.rs"]
mod test_republish_load;
#[path = "test_resource_costs.rs"]
mod test_resource_costs;
#[path = "test_run_check_evidence.rs"]
mod test_run_check_evidence;
#[path = "test_run_ids.rs"]
mod test_run_ids;
#[path = "test_run_page.rs"]
mod test_run_page;
#[path = "test_selection_variables.rs"]
mod test_selection_variables;
#[path = "test_server_errors.rs"]
mod test_server_errors;
#[path = "test_server_requests.rs"]
mod test_server_requests;
#[path = "test_service_accounts.rs"]
mod test_service_accounts;
#[path = "test_state_history_retention.rs"]
mod test_state_history_retention;
#[path = "test_statistics_recovery.rs"]
mod test_statistics_recovery;
#[path = "test_trigger_upcoming.rs"]
mod test_trigger_upcoming;
#[path = "test_types.rs"]
pub(crate) mod test_types;
#[path = "test_ui_assets.rs"]
mod test_ui_assets;
#[path = "test_unreadable_run_listing.rs"]
mod test_unreadable_run_listing;
#[path = "test_warehouse_metadata.rs"]
mod test_warehouse_metadata;
#[path = "test_worker.rs"]
mod test_worker;
#[path = "warehouse_metadata/catalog/helpers.rs"]
mod warehouse_catalog_helpers;
#[path = "warehouse_metadata/events/helpers.rs"]
mod warehouse_events_helpers;
#[path = "warehouse_history/helpers.rs"]
pub(crate) mod warehouse_history_helpers;
#[path = "warehouse_metadata/helpers.rs"]
mod warehouse_metadata_helpers;
#[path = "warehouse_metadata/preview_copy/helpers.rs"]
mod warehouse_preview_copy_helpers;
#[path = "warehouse_metadata/reconciliation/helpers.rs"]
mod warehouse_reconciliation_helpers;
#[path = "work/helpers.rs"]
mod work_helpers;
#[path = "worker_outcomes/helpers.rs"]
mod worker_outcomes_helpers;
