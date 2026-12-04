//! Clipboard, sources, transfers, collections and filesystem effects.

#[path = "../common/migration_fixture.rs"]
mod migration_fixture;
#[path = "../common/source_api.rs"]
mod source_api;

#[path = "../bs_collection_api.rs"]
mod bs_collection_api;
#[path = "../capture_events.rs"]
mod capture_events;
#[path = "../clipboard_transfer_receipt.rs"]
mod clipboard_transfer_receipt;
#[path = "../delete_job_dispatch.rs"]
mod delete_job_dispatch;
#[path = "../delete_selection.rs"]
mod delete_selection;
#[path = "../delete_shelf.rs"]
mod delete_shelf;
#[path = "../direct_transfer_api.rs"]
mod direct_transfer_api;
#[path = "../downloads.rs"]
mod downloads;
#[path = "../drag_lifecycle.rs"]
mod drag_lifecycle;
#[path = "../external_paste.rs"]
mod external_paste;
#[path = "../files_api.rs"]
mod files_api;
#[path = "../files_failures.rs"]
mod files_failures;
#[path = "../files_jobs.rs"]
mod files_jobs;
#[path = "../files_pointer.rs"]
mod files_pointer;
#[path = "../files_transfer_edges.rs"]
mod files_transfer_edges;
#[path = "../folder_browse_jobs.rs"]
mod folder_browse_jobs;
#[path = "../folder_commit.rs"]
mod folder_commit;
#[path = "../folder_copy.rs"]
mod folder_copy;
#[path = "../folder_delete_api.rs"]
mod folder_delete_api;
#[path = "../folder_import_api.rs"]
mod folder_import_api;
#[path = "../folder_standard_action.rs"]
mod folder_standard_action;
#[path = "../folder_transfer_api.rs"]
mod folder_transfer_api;
#[path = "../full_path_folders.rs"]
mod full_path_folders;
#[path = "../hardening_contracts.rs"]
mod hardening_contracts;
#[path = "../job_dispatch.rs"]
mod job_dispatch;
#[path = "../link_collection_api.rs"]
mod link_collection_api;
#[path = "../link_visual_api.rs"]
mod link_visual_api;
#[path = "../owned_timestamps.rs"]
mod owned_timestamps;
#[path = "../recycle_native.rs"]
mod recycle_native;
#[path = "../recycle_scan.rs"]
mod recycle_scan;
#[path = "../screenshot_identity.rs"]
mod screenshot_identity;
#[path = "../sharex.rs"]
mod sharex;
#[path = "../sharex_capture_policy.rs"]
mod sharex_capture_policy;
#[path = "../sharex_reconcile.rs"]
mod sharex_reconcile;
#[path = "../smart_copy.rs"]
mod smart_copy;
#[path = "../source_runtime.rs"]
mod source_runtime;
#[path = "../text_collection_api.rs"]
mod text_collection_api;
#[path = "../transfer_recycle_api.rs"]
mod transfer_recycle_api;
#[path = "../universal_transfer.rs"]
mod universal_transfer;
#[path = "../work_folder.rs"]
mod work_folder;
#[path = "../workspace_api.rs"]
mod workspace_api;
