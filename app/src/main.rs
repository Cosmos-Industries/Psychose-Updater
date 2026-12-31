//! Fenster, Symbol im Infobereich, Benachrichtigungen und Autostart. Die eigentliche Arbeit macht `psychose::engine`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::{Context, bail};
use psychose::{engine::{Engine, Event}, history, launchers::Dirs, problem};
use serde_json::{Value, json};
use std::{path::{Path, PathBuf}, sync::Arc, time::Duration};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder, WindowEvent, menu::{MenuBuilder, MenuItemBuilder}, tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent}};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

type App = Arc<Engine>;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?.map_err(|e| format!("{e:#}"))
}

/// Ist Psychose eingerichtet und soll im Hintergrund laufen?
fn background(e: &Engine) -> bool {
    e.settings().background && e.dirs.registry().is_ok_and(|r| !r.installs.is_empty() || !r.pending.is_empty())
}

fn sync_autostart(app: &AppHandle, e: &Engine) {
    let (want, a) = (background(e), app.autolaunch());
    if cfg!(debug_assertions) || a.is_enabled().is_ok_and(|on| on == want) {
        return;
    }
    let res = if want { a.enable() } else { a.disable() };
    let title = if want { "Startet ab jetzt mit dem Computer" } else { "Startet nicht mehr mit dem Computer" };
    let _ = match res {
        Ok(()) => history::add(&e.dirs, "", title, vec!["Lässt sich in den Einstellungen ändern".into()], false),
        Err(x) => history::add(&e.dirs, "", "Autostart ließ sich nicht ändern", vec![x.to_string()], true),
    };
}

/// Paketart, die sich selbst erneuern kann. Das deb-Paket gehört dem System und kann es nicht.
fn package() -> Option<&'static str> {
    if cfg!(debug_assertions) {
        None
    } else if cfg!(windows) {
        Some("windows")
    } else if std::env::var_os("APPIMAGE").is_some() {
        Some("linux")
    } else {
        let me = std::env::current_exe().ok()?;
        let known = std::process::Command::new("dpkg-query").arg("-S").arg(me).output().is_ok_and(|o| o.status.success());
        known.then_some("deb")
    }
}

/// Installiert die geladene Version der App. `again`: danach wieder starten, mit oder ohne Fenster.
fn install_app(e: &Engine, again: Option<bool>) -> anyhow::Result<()> {
    use std::process::Command;
    let (file, hash) = e.take_app()?;
    let reopen = |me: PathBuf, window: bool| {
        // Erst starten, wenn dieses Programm beendet ist, sonst holt der neue Start nur das alte Fenster vor
        Command::new("sh").args(["-c", "sleep 2; exec \"$@\"", "sh"]).arg(me).args((!window).then_some("--hidden")).spawn().context("Neu starten")
    };
    if cfg!(windows) {
        let mut c = Command::new(file);
        c.args(["/S", "/UPDATE"]);
        match again {
            Some(true) => c.args(["/R"]),
            Some(false) => c.args(["/R", "/ARGS", "--hidden"]),
            None => &mut c,
        };
        c.spawn().context("Installation starten")?;
    } else if let Some(me) = std::env::var_os("APPIMAGE").map(PathBuf::from) {
        psychose::appupdate::replace(&file, &me)?;
        if let Some(window) = again {
            reopen(me, window)?;
        }
    } else {
        // Das System fragt nach dem Passwort. Geprüft wird eine Kopie, an die danach nur noch root kommt.
        let me = std::env::current_exe()?;
        let script = "d=$(mktemp -d) && cp -- \"$1\" \"$d/a.deb\" && echo \"$2  $d/a.deb\" | sha256sum -c --quiet && dpkg -i \"$d/a.deb\"; r=$?; rm -rf -- \"$d\"; exit $r";
        let ok = Command::new("pkexec").args(["/bin/sh", "-c", script, "sh"]).arg(&file).arg(hash).status().context("Das System kann nicht nach dem Passwort fragen (pkexec fehlt)")?;
        if !ok.success() {
            anyhow::bail!("Die Installation wurde abgebrochen oder hat nicht geklappt");
        }
        if let Some(window) = again {
            reopen(me, window)?;
        }
    }
    Ok(())
}

fn install_failed(e: &Engine, x: &anyhow::Error) {
    let _ = history::add(&e.dirs, "", "Neue Version der App ließ sich nicht installieren", vec![format!("{x:#}")], true);
}

#[tauri::command]
async fn update_app(app: AppHandle, engine: State<'_, App>) -> Result<(), String> {
    let e = engine.inner().clone();
    blocking(move || {
        install_app(&e, Some(true)).inspect_err(|x| {
            install_failed(&e, x);
            e.refresh(); // damit der Knopf für den nächsten Versuch wieder da ist
        })?;
        app.exit(0);
        Ok(())
    })
    .await
}

/// Alle Befehle der Oberfläche gehen an den Kern
#[tauri::command]
async fn api(app: AppHandle, engine: State<'_, App>, name: String, args: Value) -> Result<Value, String> {
    let e = engine.inner().clone();
    blocking(move || {
        let res = e.call(&name, args);
        if matches!(name.as_str(), "setup" | "adopt" | "settings" | "drop") {
            sync_autostart(&app, &e);
        }
        res
    })
    .await
}

#[tauri::command]
async fn pick(app: AppHandle, what: String) -> Result<Vec<PathBuf>, String> {
    blocking(move || {
        let d = app.dialog().file();
        let list = match what.as_str() {
            "folder" => d.set_title("Ordner wählen").blocking_pick_folder().map(|f| vec![f]),
            "jar" => d.set_title("Mods wählen").add_filter("Mods", &["jar"]).blocking_pick_files(),
            "app" => d.set_title("Pakete der App wählen").add_filter("App", &["exe", "AppImage", "deb"]).blocking_pick_files(),
            "mrpack" => d.set_title("Modpack wählen").add_filter("Modpack", &["mrpack"]).blocking_pick_file().map(|f| vec![f]),
            "key" => d.set_title("Admin-Schlüssel wählen").add_filter("Schlüssel", &["json"]).blocking_pick_file().map(|f| vec![f]),
            _ => bail!("Unbekannte Auswahl"),
        };
        list.unwrap_or_default().into_iter().map(|f| f.into_path().context("Kein normaler Ordner")).collect()
    })
    .await
}

/// Zeigt eine Datei im Dateimanager oder öffnet sie. Nur Dinge, die der Updater selbst verwaltet.
#[tauri::command]
async fn show(app: AppHandle, engine: State<'_, App>, path: PathBuf, open: bool) -> Result<(), String> {
    let e = engine.inner().clone();
    blocking(move || {
        let ours = path == e.dirs.app || ["import", "admin", "berichte", "abstuerze"].iter().any(|d| path.starts_with(e.dirs.app.join(d))) || e.dirs.registry()?.installs.iter().any(|i| i.dir == path);
        if !ours || path.components().any(|c| c.as_os_str() == "..") {
            bail!("Diesen Ordner öffnet der Updater nicht");
        }
        if open || path.is_dir() {
            app.opener().open_path(path.to_string_lossy(), None::<&str>)?;
        } else {
            app.opener().reveal_item_in_dir(&path)?;
        }
        Ok(())
    })
    .await
}

fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn cli_path() -> PathBuf {
    let name = if cfg!(windows) { "psychose-cli.exe" } else { "psychose-cli" };
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(name))).unwrap_or_else(|| Path::new(name).into())
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let h = app.handle().clone();
    let emit = move |e: Event| {
        if let Event::Notice { title, text } = &e
            && !h.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false))
        {
            let _ = h.notification().builder().title(title).body(text).show();
        }
        let _ = h.emit("psychose", e);
    };
    let dirs = Dirs::system()?;
    problem::catch_panics(&dirs, "Psychose Updater");
    let mut engine = Engine::new(dirs, cli_path(), psychose::vorgabe::text(), Box::new(emit));
    (engine.version, engine.package) = (env!("CARGO_PKG_VERSION").into(), package().map(String::from));
    let engine = Arc::new(engine);
    app.manage(engine.clone());

    WebviewWindowBuilder::new(app, "main", WebviewUrl::default()).title("Psychose Updater").inner_size(1080.0, 760.0).min_inner_size(420.0, 520.0).visible(!std::env::args().any(|a| a == "--hidden")).build()?;

    let open = MenuItemBuilder::with_id("open", "Öffnen").build(app)?;
    let check = MenuItemBuilder::with_id("check", "Jetzt nach Updates suchen").build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Beenden").build(app)?;
    let menu = MenuBuilder::new(app).items(&[&open, &check, &quit]).build()?;
    let e = engine.clone();
    let mut tray = TrayIconBuilder::new().tooltip("Psychose Updater").menu(&menu).show_menu_on_left_click(false);
    if let Some(i) = app.default_window_icon() {
        tray = tray.icon(i.clone());
    }
    let tray = tray
        .on_menu_event(move |app, ev| match ev.id().as_ref() {
            "open" => show_window(app),
            "check" => {
                let e = e.clone();
                std::thread::spawn(move || e.refresh());
            }
            _ => app.exit(0),
        })
        .on_tray_icon_event(|t, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show_window(t.app_handle());
            }
        })
        .build(app);
    if let Err(x) = tray {
        // Nicht jede Linux-Oberfläche hat einen Infobereich. Ein zweiter Start holt das Fenster zurück.
        history::add(&engine.dirs, "", "Kein Symbol im Infobereich möglich", vec![x.to_string()], false)?;
    }

    let h = app.handle().clone();
    std::thread::spawn(move || {
        engine.start();
        sync_autostart(&h, &engine);
        loop {
            // Ein Absturz in einer Runde wird gemeldet (siehe catch_panics) und hält die nächsten nicht auf
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.tick()));
            // Die App erneuert sich nur, wenn niemand hinsieht
            if engine.app_waiting() && !h.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(true)) {
                match install_app(&engine, Some(false)) {
                    Ok(()) => return h.exit(0),
                    Err(x) => install_failed(&engine, &x),
                }
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_window(app)))
        .plugin(tauri_plugin_autostart::Builder::new().args(["--hidden"]).build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![api, pick, show, update_app])
        .setup(setup)
        .on_window_event(|w, ev| {
            // Schließen lässt den Updater im Hintergrund weiterlaufen, wenn der Spieler das so eingestellt hat
            if let WindowEvent::CloseRequested { api, .. } = ev
                && background(w.state::<App>().inner())
            {
                api.prevent_close();
                let _ = w.hide();
                let _ = w.app_handle().emit("psychose", json!({"type": "changed"}));
            }
        })
        .build(tauri::generate_context!())
        .expect("Psychose Updater starten")
        .run(|app, ev| {
            // Beim Beenden installieren, falls das Fenster bis zuletzt offen war
            if let RunEvent::Exit = ev
                && let Some(e) = app.try_state::<App>()
                && e.app_waiting()
                && let Err(x) = install_app(&e, None)
            {
                install_failed(&e, &x);
            }
        });
}
