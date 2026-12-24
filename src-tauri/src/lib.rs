mod commands;
pub mod connectors;
mod diagnostic_log;
mod engine;
mod error;
pub mod mcp;
mod models;
mod services;
pub mod state;

#[cfg(any(test, feature = "perf-harness"))]
#[doc(hidden)]
pub mod perf_harness;

#[cfg(all(feature = "project-v5", feature = "perf-harness"))]
#[doc(hidden)]
pub mod project_persistence_harness;

#[cfg(all(feature = "project-v5", feature = "perf-harness"))]
#[doc(hidden)]
pub mod perf_project_v5;

#[cfg(all(feature = "project-v5", feature = "perf-harness"))]
#[doc(hidden)]
pub mod perf_project_v5_ui;

use state::AppState;
use tauri::Manager;

fn initialize_graph_new_cache<E>(
    state: &AppState,
    directory: Result<std::path::PathBuf, E>,
) -> Result<(), &'static str> {
    let directory = directory.map_err(|_| "path_unavailable")?;
    state
        .set_graph_cache_directory(&directory)
        .map_err(|_| "initialization_failed")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app_state = AppState::new().expect("Failed to initialize application state");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_os::init())
        .manage(app_state)
        .setup(|app| {
            mcp::broker::configure_tauri_broker(app)
                .map_err(|error| Box::<dyn std::error::Error>::from(error.to_string()))?;
            let handle = app.handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(reason) = initialize_graph_new_cache(
                    &handle.state::<AppState>(), handle.path().app_cache_dir(),
                ) {
                    eprintln!("{}", serde_json::json!({
                        "event": "graph_new_cache_disabled", "mode": "memory_only", "reason": reason,
                    }));
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::project_ui_probe_commands::project_ui_probe_configuration,
            commands::project_ui_probe_commands::project_ui_probe_begin,
            commands::project_ui_probe_commands::project_ui_probe_finish,
            commands::project_ui_probe_commands::project_ui_probe_publish,
            commands::calculated_column_commands::validate_calculated_column,
            commands::calculated_column_commands::upsert_calculated_column,
            commands::calculated_column_commands::convert_calculated_column_to_values,
            commands::mcp_commands::start_mcp_server,
            commands::mcp_commands::plan_vscode_mcp_launch,
            commands::mcp_commands::execute_vscode_mcp_launch,
            commands::mcp_commands::stop_mcp_server,
            commands::mcp_commands::get_mcp_server_status,
            commands::mcp_commands::get_mcp_settings,
            commands::mcp_commands::save_mcp_settings,
            commands::mcp_commands::generate_mcp_token,
            commands::mcp_commands::list_mcp_audit_entries,
            commands::mcp_commands::register_application_command_dispatcher,
            commands::mcp_commands::complete_application_command,
            commands::mcp_commands::unregister_application_command_dispatcher,
            commands::data_link_commands::test_postgres_connection,
            commands::data_link_commands::test_server_connection,
            commands::data_link_commands::list_connection_profiles,
            commands::data_link_commands::save_connection_profile,
            commands::data_link_commands::delete_connection_profile,
            commands::data_link_commands::save_connection_profile_password,
            commands::data_link_commands::remove_connection_profile_password,
            commands::data_link_commands::connection_storage_capabilities,
            commands::data_link_commands::list_odbc_data_sources,
            commands::data_link_commands::list_server_source_objects,
            commands::data_link_commands::get_server_source_schema,
            commands::data_link_commands::preview_server_source_object,
            commands::data_link_commands::import_server_snapshot,
            commands::data_link_commands::update_project_data_link,
            commands::data_link_commands::list_project_data_links,
            commands::data_link_commands::refresh_project_data_link,
            commands::data_link_commands::validate_postgres_query,
            commands::data_link_commands::describe_postgres_query,
            commands::data_link_commands::list_postgres_source_objects,
            commands::data_link_commands::get_postgres_source_schema,
            commands::data_link_commands::preview_postgres_source_object,
            commands::data_link_commands::import_postgres_snapshot,
            commands::data_link_commands::list_sqlite_source_objects,
            commands::data_link_commands::preview_sqlite_source_object,
            commands::data_link_commands::import_selected_sqlite,
            commands::data_link_commands::cancel_sqlite_import,
            commands::data_commands::import_file,
            commands::data_commands::list_datasets,
            commands::data_commands::delete_dataset,
            commands::data_commands::query_table,
            commands::data_commands::query_table_window,
            commands::data_commands::query_table_navigation_window,
            commands::data_commands::query_table_navigation_row_ids,
            commands::data_commands::prepare_table_navigation_benchmark,
            commands::data_commands::prepare_table_query_session,
            commands::data_commands::get_table_query_session_status,
            commands::data_commands::release_table_query_session,
            commands::data_commands::cancel_table_navigation_request,
            commands::data_commands::get_dataset_generation,
            commands::data_commands::locate_table_row,
            commands::data_commands::query_table_filter_values,
            commands::distribution_commands::compute_distribution_report,
            commands::graph_data_commands::stream_graph_data,
            commands::graph_data_commands::cancel_graph_data,
            commands::graph_new_commands::probe_graph_new_transport,
            commands::graph_new_commands::render_graph_new,
            commands::graph_new_commands::cancel_graph_new,
            commands::graph_new_commands::close_graph_new,
            commands::data_commands::execute_sql_query,
            commands::data_commands::preflight_create_table_from_sql_query,
            commands::data_commands::create_table_from_sql_query,
            commands::data_commands::create_table,
            commands::data_commands::create_table_from_rows,
            commands::data_commands::create_managed_table,
            commands::data_commands::add_row,
            commands::data_commands::add_rows,
            commands::data_commands::apply_added_rows,
            commands::data_commands::update_cell,
            commands::data_commands::clear_cells,
            commands::data_commands::update_cells,
            commands::data_commands::delete_row,
            commands::data_commands::delete_rows,
            commands::data_commands::delete_rows_with_change_set,
            commands::data_commands::delete_columns_with_change_set,
            commands::data_commands::alter_column_with_change_set,
            commands::data_commands::alter_columns_type_with_change_set,
            commands::data_commands::rename_dataset,
            commands::data_commands::add_column,
            commands::data_commands::add_column_with_change_set,
            commands::data_commands::add_columns_with_change_set,
            commands::data_commands::insert_column_at,
            commands::data_commands::reorder_column,
            commands::data_commands::reorder_column_if_generation,
            commands::data_commands::delete_column,
            commands::data_commands::rename_column,
            commands::data_commands::change_column_type,
            commands::data_commands::paste_at_position,
            commands::data_commands::paste_at_position_with_change_set,
            commands::data_commands::apply_table_change_set,
            commands::data_commands::drop_table_change_set,
            commands::data_commands::restore_snapshot,
            commands::data_commands::get_column_display_props,
            commands::data_commands::set_column_display_props,
            commands::stats_commands::get_column_stats,
            commands::stats_commands::get_descriptive_stats,
            commands::fit_model_commands::fit_model,
            commands::fit_model_commands::save_fit_model_columns,
            commands::fit_y_by_x_commands::fit_y_by_x,
            commands::hypothesis_test_commands::run_hypothesis_test,
            commands::msa_commands::run_msa,
            commands::msa_commands::run_msa_emp_shift,
            commands::msa_commands::cancel_msa_emp_shift,
            commands::control_chart_commands::run_control_chart,
            commands::engineering_context_commands::get_engineering_context,
            commands::control_chart_commands::inspect_control_chart_point,
            commands::control_chart_commands::inspect_control_chart_selection,
            commands::pareto_commands::run_pareto,
            commands::oc_curve_commands::run_oc_curve,
            commands::partial_least_squares_commands::run_partial_least_squares,
            commands::discriminant_commands::run_discriminant,
            commands::factor_analysis_commands::run_factor_analysis,
            commands::principal_components_commands::run_principal_components,
            commands::multivariate_correlation_commands::run_multivariate_correlation,
            commands::process_screening_commands::run_process_screening,
            commands::tabulate_commands::prepare_tabulate_session,
            commands::tabulate_commands::get_tabulate_session_status,
            commands::tabulate_commands::release_tabulate_session,
            commands::tabulate_commands::query_tabulate_window,
            commands::tabulate_commands::query_tabulate_totals,
            commands::tabulate_commands::materialize_tabulate_table,
            commands::tabulate_commands::cancel_tabulate_request,
            commands::io_commands::export_csv,
            commands::io_commands::authorize_csv_export_root,
            commands::io_commands::revoke_csv_export_root,
            commands::io_commands::inspect_authorized_csv_target,
            commands::io_commands::export_csv_authorized,
            commands::io_commands::import_sqlite,
            commands::io_commands::export_sqlite,
            commands::io_commands::export_csv_zip,
            commands::io_commands::export_csv_zip_subset,
            commands::io_commands::export_sqlite_subset,
            commands::history_commands::capture_project_snapshot,
            commands::history_commands::restore_project_snapshot,
            commands::project_commands::init_project,
            commands::project_commands::create_project,
            commands::project_commands::open_project,
            commands::project_commands::open_project_v5,
            commands::project_commands::preflight_project_migration,
            commands::project_commands::migrate_project_v5,
            commands::project_commands::cancel_project_migration,
            commands::project_commands::create_project_draft_v5,
            commands::project_commands::list_recoverable_project_drafts,
            commands::project_commands::recover_project_draft_v5,
            commands::project_commands::close_project_v5,
            commands::project_commands::checkpoint_project_v5,
            commands::project_commands::snapshot_project_v5,
            commands::project_commands::project_v5_enabled,
            commands::project_commands::list_project_catalog,
            commands::project_commands::get_project_topology,
            commands::project_commands::move_project_table_group,
            commands::project_commands::copy_project_table_group,
            commands::project_commands::cancel_project_group_operation,
            commands::project_commands::export_project_table_group,
            commands::project_commands::import_project_table_group,
            commands::project_commands::preview_project_table_action,
            commands::project_commands::get_project_document,
            commands::project_commands::get_project_setting,
            commands::project_commands::list_project_history,
            commands::project_commands::get_project_workflow_run_state,
            commands::project_commands::get_project_table_lifecycle_event,
            commands::project_commands::get_project_history_frontier,
            commands::project_commands::apply_project_table_lifecycle,
            commands::project_commands::capture_project_data_snapshot,
            commands::project_commands::list_project_data_snapshots,
            commands::project_commands::restore_project_data_snapshot,
            commands::project_commands::delete_project_data_snapshot,
            commands::project_commands::commit_project_records,
            commands::project_commands::resolve_project_operation,
            commands::project_commands::get_project_persistence_status,
            commands::project_commands::save_project,
            commands::project_commands::get_current_project,
            commands::project_commands::extract_workflow,
            commands::project_commands::run_workflow,
            commands::project_commands::acknowledge_workflow_commit,
            commands::project_commands::export_table,
            commands::project_commands::export_tables_sptb_zip,
            commands::project_commands::import_table,
            commands::project_commands::import_graph,
            commands::project_commands::preflight_create_table_transform,
            commands::project_commands::create_table_transform,
            commands::project_commands::preflight_run_table_transform,
            commands::project_commands::run_table_transform,
            commands::project_commands::rebind_table_transform,
            commands::project_commands::export_table_transform,
            commands::project_commands::import_table_transform,
            commands::table_commands::get_columns,
            commands::table_commands::get_column_descriptors,
            commands::table_commands::sort_table,
            commands::table_commands::subset_table,
            commands::table_commands::transpose_table,
            commands::table_commands::stack_table,
            commands::table_commands::split_table,
            commands::table_commands::summary_table,
            commands::table_commands::join_tables,
            commands::table_commands::update_table,
            commands::table_commands::concatenate_tables,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            let state = app_handle.state::<AppState>();
            if let Err(error) = tauri::async_runtime::block_on(state.mcp_server.stop()) {
                eprintln!("failed to stop MCP server during application exit: {error}");
            }
        }
    });
}
