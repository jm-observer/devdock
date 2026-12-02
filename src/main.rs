#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod history;
mod links;
mod model;
mod projects;
mod tasks;
mod terminal;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(terminal::TermState::default())
        .invoke_handler(tauri::generate_handler![
            projects::projects_list,
            projects::projects_rescan,
            projects::projects_config,
            projects::projects_add_root,
            projects::projects_add_manual,
            projects::projects_remove,
            tasks::tasks_list,
            history::history_list,
            history::history_hook_status,
            history::history_install_hook,
            terminal::term_spawn,
            terminal::term_write,
            terminal::term_resize,
            terminal::term_kill,
            links::links_resolve,
            links::links_open,
            links::links_reveal,
        ])
        .build(tauri::generate_context!())
        .expect("error while building devdock")
        .run(|app, event| {
            // 退出时杀掉所有终端的进程树（terminal 模块）
            if let tauri::RunEvent::Exit = event {
                use tauri::Manager;
                app.state::<terminal::TermState>().kill_all();
            }
        });
}
