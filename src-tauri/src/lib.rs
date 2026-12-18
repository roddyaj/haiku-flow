mod commands;
mod git;
mod gitlab;
mod scan;
mod store;
mod token;

use std::sync::Arc;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            let tokens = Arc::new(token::Tokens::new());
            let warm = tokens.clone();
            std::thread::spawn(move || warm.warm_up());
            app.manage(commands::AppState::load(dir, tokens));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::default_config,
            commands::save_config,
            commands::token_status,
            commands::save_token,
            commands::clear_token,
            commands::list_repos,
            commands::repo_status,
            commands::fetch_repo,
            commands::list_changes,
            commands::list_branches,
            commands::checkout_branch,
            commands::pull_repo,
            commands::set_hidden,
            commands::set_manual_issue,
            commands::issue_details,
            commands::my_merge_requests,
            commands::my_finished_merge_requests,
            commands::mrs_to_review,
            commands::milestone_issues,
            commands::set_issue_order,
            commands::mr_approvals,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
