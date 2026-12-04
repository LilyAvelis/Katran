//! Shelf, catalogue, preferences and document APIs.

#[path = "../common/migration_fixture.rs"]
mod migration_fixture;
#[path = "../common/source_api.rs"]
mod source_api;

#[path = "../actions_presentation.rs"]
mod actions_presentation;
#[path = "../api.rs"]
mod api;
#[path = "../catalogue.rs"]
mod catalogue;
#[path = "../catalogue_snapshot_api.rs"]
mod catalogue_snapshot_api;
#[path = "../category_navigation.rs"]
mod category_navigation;
#[path = "../density_api.rs"]
mod density_api;
#[path = "../desktop_assets_api.rs"]
mod desktop_assets_api;
#[path = "../desktop_cursor_api.rs"]
mod desktop_cursor_api;
#[path = "../desktop_shelf_api.rs"]
mod desktop_shelf_api;
#[path = "../details_provider_api.rs"]
mod details_provider_api;
#[path = "../details_view_api.rs"]
mod details_view_api;
#[path = "../emoji_catalogue_api.rs"]
mod emoji_catalogue_api;
#[path = "../enter_shortcuts.rs"]
mod enter_shortcuts;
#[path = "../interaction.rs"]
mod interaction;
#[path = "../links_api.rs"]
mod links_api;
#[path = "../localization_api.rs"]
mod localization_api;
#[path = "../origin.rs"]
mod origin;
#[path = "../pages_api.rs"]
mod pages_api;
#[path = "../palette_tab_visibility.rs"]
mod palette_tab_visibility;
#[path = "../pinned_api.rs"]
mod pinned_api;
#[path = "../pinned_order.rs"]
mod pinned_order;
#[path = "../pinned_preview.rs"]
mod pinned_preview;
#[path = "../pinned_properties.rs"]
mod pinned_properties;
#[path = "../pinned_sort_api.rs"]
mod pinned_sort_api;
#[path = "../pods_api.rs"]
mod pods_api;
#[path = "../pods_metadata.rs"]
mod pods_metadata;
#[path = "../pods_transfer.rs"]
mod pods_transfer;
#[path = "../select_all_api.rs"]
mod select_all_api;
#[path = "../settings.rs"]
mod settings;
#[path = "../shortcuts_contract.rs"]
mod shortcuts_contract;
#[path = "../sorting.rs"]
mod sorting;
#[path = "../sorting_api.rs"]
mod sorting_api;
#[path = "../storage_recovery.rs"]
mod storage_recovery;
#[path = "../tab_api.rs"]
mod tab_api;
#[path = "../tab_layout.rs"]
mod tab_layout;
#[path = "../tab_order_api.rs"]
mod tab_order_api;
#[path = "../tab_preferences_api.rs"]
mod tab_preferences_api;
#[path = "../tab_visibility.rs"]
mod tab_visibility;
#[path = "../tab_visibility_api.rs"]
mod tab_visibility_api;
#[path = "../table_formats.rs"]
mod table_formats;
#[path = "../table_view.rs"]
mod table_view;
#[path = "../tables_api.rs"]
mod tables_api;
#[path = "../tabs.rs"]
mod tabs;
#[path = "../tag_reorder_api.rs"]
mod tag_reorder_api;
#[path = "../tag_scoped_migration_api.rs"]
mod tag_scoped_migration_api;
#[path = "../tag_slots.rs"]
mod tag_slots;
#[path = "../tag_slots_api.rs"]
mod tag_slots_api;
#[path = "../tag_sort_api.rs"]
mod tag_sort_api;
#[path = "../tag_sort_desktop.rs"]
mod tag_sort_desktop;
#[path = "../text_flow.rs"]
mod text_flow;
#[path = "../text_fragments_api.rs"]
mod text_fragments_api;
#[path = "../themes_api.rs"]
mod themes_api;
