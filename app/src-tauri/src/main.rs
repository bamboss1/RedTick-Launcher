#![windows_subsystem = "windows"]

mod assets;
mod auth;
mod diagnostic;
mod forge;
mod game;
mod game_catalogue;
mod java;
mod journal;
mod lab;
mod layout;
mod library;
mod market;
mod mods;
mod packs;
mod performance;
mod preferences;
mod profiles;
mod runtime;
mod server;
mod settings;
mod skin;
mod sources;
mod versions;
mod worlds;

// Integration fixtures are shared only by this repository's test builds.
#[cfg(test)]
fn test_tools() -> std::path::PathBuf {
    let tools = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("expected app/src-tauri under the repository")
        .join(".tools");
    if let Some(id) = std::env::var_os("REDTICK_TEST_SEED") {
        let name = id.to_str().unwrap();
        assert!(
            name.starts_with("qa-seed-")
                && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        );
        let isolated = tools.join("tmp").join(name);
        worlds::real_dir(&isolated).unwrap();
        assert!(worlds::single_file(&isolated.join(".fixture")));
        return isolated;
    }
    tools
}

// Never register this as an IPC command. Callers construct the target themselves.
fn desktop_open(target: &str) -> Result<(), &'static str> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let path: Vec<_> = target.encode_utf16().chain([0]).collect();
    // SAFETY: the terminated string stays alive for the duration of ShellExecuteW.
    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::w!("open"),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if code as isize <= 32 {
        Err("无法打开系统默认程序。")
    } else {
        Ok(())
    }
}

#[tauri::command]
fn window_action(window: tauri::WebviewWindow, action: &str) -> Result<bool, &'static str> {
    let error = "无法更改窗口状态。";
    match action {
        "minimize" => window.minimize(),
        "maximize" => {
            if window.is_maximized().unwrap_or(false) {
                window.unmaximize()
            } else {
                window.maximize()
            }
        }
        "close" => window.close(),
        "drag" => window.start_dragging(),
        "status" => Ok(()),
        _ => return Err(error),
    }
    .map_err(|_| error)?;
    Ok(window.is_maximized().unwrap_or(false))
}
fn start() -> Result<(), &'static str> {
    let profile = layout::initialize()?;
    journal::event("INFO START");
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        journal::event("ERROR INTERNAL");
        previous(info);
    }));
    let result = tauri::Builder::default()
        .setup(move |app| {
            let result=app.config().app.windows.first().and_then(|config|{
                let mut builder=tauri::WebviewWindowBuilder::from_config(app,config).ok()?;
                if let Some(dir)=profile{builder=builder.data_directory(dir)}
                builder.build().ok()
            });
            if result.is_none(){
                journal::event("ERROR WINDOW_INIT");
                show_error("无法创建窗口。请确认 Microsoft Edge WebView2 Runtime 可用，并检查安装目录和磁盘空间。");
                app.handle().exit(1);
            }else{
                journal::event("INFO WINDOW_READY");
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed=event {
                journal::event("INFO WINDOW_CLOSED");
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // OS close (including Alt+F4) must also respect the non-cancellable
                // interval between publishing files and updating their catalogue.
                if game::busy() || packs::publishing() || market::manage::publishing() || profiles::operations::publishing() || worlds::world_progress().is_some() || market::datapack::busy() {
                    api.prevent_close();
                    let _ = window.minimize();
                }
            }
            if let tauri::WindowEvent::Focused(active) = event {
                use tauri::Manager;
                if let Some(view) = window.get_webview_window("main") {
                    performance::set_active(&view, *active);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            window_action,
            layout::data_mode,
            layout::switch_data_root,
            journal::ui_failure,
            journal::export_diagnostics,
            preferences::preferences,
            preferences::open_location,
            preferences::transfer_preferences,
            library::select_library,
            java::inspect_java,
            performance::memory_budget,
            lab::preflight,
            assets::asset_mirror,
            assets::sync_resources,
            assets::interrupted_resources,
            assets::pause_resources,
            assets::resource_status,
            profiles::profiles,
            profiles::operations::instance_summary,
            profiles::operations::preview_instance,
            profiles::operations::commit_instance,
            profiles::operations::export_instance,
            profiles::save_profile,
            profiles::switch_profile,
            profiles::archive_profile,
            profiles::open_profile,
            mods::manage_mods,
            market::market_search,
            game_catalogue::prism_catalogue,
            game_catalogue::official_versions,
            game_catalogue::official_version_detail,
            game_catalogue::loader_catalogue,
            game_catalogue::java_catalogue,
            auth::device_hint,
            auth::renew_account,
            auth::external_account,
            auth::discover_auth,
            market::manage::mod_hashes,
            market::market_versions,
            market::market_install,
            market::market_library,
            market::browse::resource_search,
            market::browse::resource_resolve,
            market::manage::mod_report,
            market::manage::mod_batch,
            market::manage::resource_history,
            market::manage::resource_rollback,
            market::browse::resource_project,
            market::browse::resource_media,
            market::browse::resource_open,
            market::browse::resource_filters,
            market::browse::resource_pack,
            market::manage::resource_plan,
            market::manage::resource_install,
            market::manage::resource_remove,
            market::manage::resource_local,
            market::manage::resource_cancel,
            market::manage::resource_progress,
            market::manage::resource_inventory,
            market::recovery::recover_install,
            versions::list_versions,
            versions::install_version,
            versions::installation_target,
            versions::create_installation,
            server::validate_server,
            worlds::list_worlds,
            worlds::history::set_backup_policy,
            worlds::history::verify_backup,
            worlds::history::export_backup,
            worlds::history::delete_backup,
            worlds::plan_datapack_copy,
            worlds::map_zip::preview_map_zip,
            worlds::map_zip::import_map_zip,
            market::datapack::data_library,
            sources::source_search,
            sources::source_site,
            sources::ftb_manifest,
            sources::solder::solder_manifest,
            sources::smithed::preview_smithed,
            sources::smithed::download_smithed,
            market::datapack::add_datapack,
            market::datapack::import_datapack,
            worlds::plan_world_copy,
            worlds::copy_world,
            worlds::world_progress,
            worlds::cancel_world_copy,
            runtime::runtime_check,
            runtime::runtime_list,
            runtime::runtime_import,
            assets::download_tasks,
            assets::forget_download,
            assets::interrupt_download,
            versions::runtime_required,
            auth::accounts,
            auth::choose_account,
            auth::login,
            auth::cancel_login,
            diagnostic::diagnose,
            diagnostic::export_game_diagnosis,
            settings::video_settings,
            packs::preview_pack,
            packs::pack_exports,
            packs::export_pack,
            packs::pack_updates,
            packs::preview_pack_update,
            packs::select_pack_files,
            packs::pack_status,
            packs::cancel_pack,
            game::play,
            game::play_local,
            game::launch_status,
            game::play_targets,
            game::stats::game_stats,
            skin::export_skin,
            market::transfer::cache::download_cache,
            worlds::world_size,
            worlds::schematics::list_schematics,
            worlds::schematics::describe_schematic,
            worlds::schematics::plan_schematic_copy,
            worlds::schematics::export_schematic,
            server::server_status
        ])
        .run(tauri::generate_context!());
    if result.is_err() {
        journal::event("ERROR WINDOW_INIT");
        return Err(
            "窗口初始化失败。请检查 Microsoft Edge WebView2 Runtime、安装目录和磁盘可用空间。",
        );
    }
    journal::event("INFO EXIT");
    Ok(())
}
fn main() {
    if let Err(message) = start() {
        show_error(message)
    }
}
fn show_error(message: &str) {
    rfd::MessageDialog::new()
        .set_title("RedTick Launcher")
        .set_level(rfd::MessageLevel::Error)
        .set_description(message)
        .show();
}
