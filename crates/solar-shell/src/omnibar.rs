// ==============================================================================
// SolarUI Omnibar
// Raycast & Spotlight Grade Unified Command & Search Hub
// - Instant Math Calculator (= 25 * 1024, sqrt, sin, hex, bin)
// - Unit & Currency Converter (usd to try, km in miles, c in f, gb in mb)
// - Process Killer (kill <proc>)
// - System Commands (game, berp, theme, lock, reboot, power)
// - Fuzzy Desktop Application Launcher
// ==============================================================================

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Entry, EventControllerKey, Image, Label, ListBox, ListBoxRow, Orientation,
    ScrolledWindow, Window,
};
use std::process::Command;
use std::sync::{Arc, Mutex};

use crate::apps::{scan_desktop_applications, AppInfo};
use crate::living_flow::{apply_living_flow_theme, FluidCloud, FluidCloudTone};

#[derive(Clone, Debug)]
pub enum OmnibarItemType {
    App(AppInfo),
    Calculation(String, f64),
    Conversion(String, String),
    Clipboard(String, String), // raw_entry, decoded_text
    ProcessKill(u32, String),
    SystemAction(String, String, String), // id, label, command
    WebSearch(String, String),            // query, url
    AiQuery(String),                      // prompt
}

#[derive(Clone, Debug)]
pub struct OmnibarItem {
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub icon_name: Option<String>,
    pub item_type: OmnibarItemType,
}

fn omnibar_pid_path() -> std::path::PathBuf {
    let runtime_dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    std::path::PathBuf::from(runtime_dir).join("solar-omnibar.pid")
}

pub fn launch_omnibar_window() {
    let pid_file = omnibar_pid_path();
    if let Ok(existing_str) = std::fs::read_to_string(&pid_file) {
        if let Ok(existing_pid) = existing_str.trim().parse::<u32>() {
            if existing_pid != std::process::id()
                && std::path::Path::new(&format!("/proc/{existing_pid}")).exists()
            {
                let _ = Command::new("sh")
                    .args(["-c", &format!("kill -TERM {existing_pid} 2>/dev/null || kill -9 {existing_pid} 2>/dev/null")])
                    .status();
                let _ = std::fs::remove_file(&pid_file);
                return;
            }
        }
    }
    let _ = std::fs::write(&pid_file, format!("{}\n", std::process::id()));

    glib::set_prgname(Some("solar-omnibar"));
    glib::set_application_name("SolarUI Omnibar");

    if let Err(err) = gtk4::init() {
        eprintln!("Failed to initialize GTK4: {}", err);
        let _ = std::fs::remove_file(&pid_file);
        return;
    }

    let main_loop = glib::MainLoop::new(None, false);
    build_omnibar_ui(main_loop.clone());
    main_loop.run();
    let _ = std::fs::remove_file(&pid_file);
}

fn resolve_omnibar_icon(icon_opt: Option<&str>, size: i32) -> Image {
    let icon_str = icon_opt.unwrap_or("application-x-executable");
    let mut candidates = Vec::new();
    if icon_str.starts_with('/') {
        candidates.push(std::path::PathBuf::from(icon_str));
    } else {
        for base in [
            "/usr/share/icons/hicolor/128x128/apps",
            "/usr/share/icons/hicolor/256x256/apps",
            "/usr/share/icons/hicolor/64x64/apps",
            "/usr/share/icons/hicolor/48x48/apps",
            "/usr/share/pixmaps",
        ] {
            candidates.push(std::path::Path::new(base).join(format!("{}.png", icon_str)));
        }
    }
    for cand in candidates {
        if cand.exists() {
            if let Ok(bytes) = std::fs::read(&cand) {
                let gbytes = glib::Bytes::from(&bytes);
                if let Ok(texture) = gdk::Texture::from_bytes(&gbytes) {
                    let img = Image::from_paintable(Some(&texture));
                    img.set_pixel_size(size);
                    return img;
                }
            }
        }
    }
    let img = Image::from_icon_name(icon_str);
    img.set_pixel_size(size);
    img
}

fn build_omnibar_ui(main_loop: glib::MainLoop) {
    let extra_css = r#"
        window {
            background-color: transparent;
        }

        .omnibar-card {
            background: linear-gradient(180deg, rgba(23, 24, 29, 0.98) 0%, rgba(17, 18, 22, 0.98) 100%);
            border: 1px solid rgba(255, 255, 255, 0.10);
            border-radius: 24px;
            padding: 18px 20px 14px 20px;
            box-shadow: 0 24px 56px rgba(0, 0, 0, 0.78);
        }

        .omnibar-entry {
            background-color: rgba(36, 38, 45, 0.95);
            background-image: none;
            color: #f4f4f6;
            border: 1px solid rgba(255, 255, 255, 0.11);
            border-radius: 999px;
            font-size: 14px;
            font-weight: 500;
            padding: 10px 20px;
            margin-bottom: 12px;
            transition: all 200ms cubic-bezier(0.22, 1, 0.36, 1);
        }

        .omnibar-entry, .omnibar-entry:focus, .omnibar-entry:focus-within {
            outline: none;
            outline-width: 0px;
            outline-color: transparent;
        }

        .omnibar-entry:focus {
            border-color: rgba(255, 255, 255, 0.28);
            box-shadow: none;
            background-color: rgba(44, 46, 54, 0.98);
        }

        .results-list {
            background-color: transparent;
        }

        .result-row {
            background-color: rgba(255, 255, 255, 0.02);
            border: 1px solid transparent;
            border-radius: 16px;
            padding: 9px 14px;
            margin-bottom: 5px;
            transition: all 160ms cubic-bezier(0.22, 1, 0.36, 1);
        }

        .result-row:hover {
            background-color: rgba(255, 255, 255, 0.055);
            border-color: rgba(255, 255, 255, 0.09);
        }

        .result-row:selected {
            background: rgba(255, 255, 255, 0.105);
            border: 1px solid rgba(255, 255, 255, 0.16);
            box-shadow: 0 4px 14px rgba(0, 0, 0, 0.32);
        }

        .result-title {
            color: #f4f4f6;
            font-size: 13.8px;
            font-weight: 700;
        }

        .result-subtitle {
            color: #9ca3af;
            font-size: 11.8px;
        }

        .result-badge {
            background-color: rgba(255, 255, 255, 0.075);
            color: #d4d4d8;
            border: 1px solid rgba(255, 255, 255, 0.12);
            border-radius: 999px;
            padding: 3px 11px;
            font-size: 10.5px;
            font-weight: 700;
        }

        .footer-hint {
            color: #8e929b;
            font-size: 11.5px;
            font-weight: 500;
            margin-top: 8px;
            padding-left: 4px;
        }

        .omnibar-close-btn {
            background: rgba(255, 255, 255, 0.07);
            background-image: none;
            color: #d4d4d8;
            border: 1px solid rgba(255, 255, 255, 0.12);
            border-radius: 999px;
            padding: 8px 16px;
            margin-bottom: 12px;
            font-size: 12.5px;
            font-weight: 700;
            transition: all 180ms cubic-bezier(0.22, 1, 0.36, 1);
        }
        .omnibar-close-btn:hover {
            background: #c83b22;
            background-image: none;
            color: #ffffff;
            border-color: rgba(255, 255, 255, 0.25);
        }
        .omnibar-close-btn:active {
            transform: scale(0.95);
        }
    "#;
    apply_living_flow_theme(extra_css);
    trigger_clipboard_prefetch();

    let window = Window::builder()
        .title("SolarUI Omnibar")
        .decorated(false)
        .default_width(700)
        .default_height(470)
        .resizable(false)
        .build();

    let loop_quit = main_loop.clone();
    window.connect_close_request(move |_| {
        let _ = std::fs::remove_file(omnibar_pid_path());
        loop_quit.quit();
        glib::Propagation::Proceed
    });

    let root_box = GtkBox::new(Orientation::Vertical, 0);
    root_box.add_css_class("omnibar-card");

    // Search input + visible Close (Esc) capsule row
    let top_row = GtkBox::new(Orientation::Horizontal, 10);
    let entry = Entry::new();
    entry.add_css_class("omnibar-entry");
    entry.set_hexpand(true);
    entry.set_placeholder_text(Some("Uygulama, komut, matematik (=25*64), döviz (100 usd to try) veya pano (cb)..."));
    top_row.append(&entry);

    let close_btn = gtk4::Button::with_label("✕ Esc");
    close_btn.add_css_class("omnibar-close-btn");
    close_btn.set_tooltip_text(Some("Omnibar'ı Kapat (Esc veya Super+Space)"));
    let win_close_btn = window.downgrade();
    let loop_close_btn = main_loop.clone();
    close_btn.connect_clicked(move |_| {
        let _ = std::fs::remove_file(omnibar_pid_path());
        if let Some(w) = win_close_btn.upgrade() {
            w.close();
        }
        loop_close_btn.quit();
    });
    top_row.append(&close_btn);
    root_box.append(&top_row);

    // Results container
    let scrolled = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .build();

    let list_box = ListBox::new();
    list_box.add_css_class("results-list");
    list_box.set_selection_mode(gtk4::SelectionMode::Single);
    scrolled.set_child(Some(&list_box));
    root_box.append(&scrolled);

    // Footer hints + Live Fluid Cloud capsule
    let footer_box = GtkBox::new(Orientation::Horizontal, 12);
    footer_box.set_margin_top(6);
    let hint_label = Label::new(Some("↑↓ Seç  •  Enter Çalıştır / Kopyala  •  Esc Kapat"));
    hint_label.add_css_class("footer-hint");
    hint_label.set_hexpand(true);
    hint_label.set_halign(gtk4::Align::Start);
    footer_box.append(&hint_label);

    let fluid_cloud = FluidCloud::new("Arama Hazır");
    footer_box.append(fluid_cloud.widget());
    root_box.append(&footer_box);

    window.set_child(Some(&root_box));

    // Shared state
    let cached_apps = Arc::new(scan_desktop_applications());
    let current_items: Arc<Mutex<Vec<OmnibarItem>>> = Arc::new(Mutex::new(Vec::new()));

    // Key event controller for entry
    let key_controller = EventControllerKey::new();
    key_controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let list_weak = list_box.downgrade();
    let win_weak = window.downgrade();
    let items_ref = current_items.clone();
    let loop_action = main_loop.clone();

    key_controller.connect_key_pressed(move |_ctrl, key, _code, _modifier| {
        if key == gdk::Key::Escape {
            let _ = std::fs::remove_file(omnibar_pid_path());
            if let Some(win) = win_weak.upgrade() {
                win.close();
            }
            loop_action.quit();
            return glib::Propagation::Stop;
        }

        if key == gdk::Key::Down {
            if let Some(list) = list_weak.upgrade() {
                let cur = list.selected_row().map(|r| r.index()).unwrap_or(-1);
                if let Some(next_row) = list.row_at_index(cur + 1) {
                    list.select_row(Some(&next_row));
                }
            }
            return glib::Propagation::Stop;
        }

        if key == gdk::Key::Up {
            if let Some(list) = list_weak.upgrade() {
                let cur = list.selected_row().map(|r| r.index()).unwrap_or(0);
                if cur > 0 {
                    if let Some(prev_row) = list.row_at_index(cur - 1) {
                        list.select_row(Some(&prev_row));
                    }
                }
            }
            return glib::Propagation::Stop;
        }

        if key == gdk::Key::Return || key == gdk::Key::KP_Enter {
            let selected_idx = list_weak
                .upgrade()
                .and_then(|l| l.selected_row().map(|r| r.index()))
                .unwrap_or(0);

            let item_opt = items_ref
                .lock()
                .ok()
                .and_then(|items| items.get(selected_idx as usize).cloned());

            if let Some(item) = item_opt {
                execute_omnibar_item(&item);
                let _ = std::fs::remove_file(omnibar_pid_path());
                if let Some(win) = win_weak.upgrade() {
                    win.close();
                }
                loop_action.quit();
            }
            return glib::Propagation::Stop;
        }

        glib::Propagation::Proceed
    });
    window.add_controller(key_controller);

    // Entry activate handler (Enter key inside GtkEntry)
    let win_act = window.downgrade();
    let loop_act = main_loop.clone();
    let items_act = current_items.clone();
    let list_act = list_box.downgrade();
    entry.connect_activate(move |_| {
        let selected_idx = list_act
            .upgrade()
            .and_then(|l| l.selected_row().map(|r| r.index()))
            .unwrap_or(0);

        let item_opt = items_act
            .lock()
            .ok()
            .and_then(|items| items.get(selected_idx as usize).cloned());

        if let Some(item) = item_opt {
            execute_omnibar_item(&item);
            if let Some(win) = win_act.upgrade() {
                win.close();
            }
            loop_act.quit();
        }
    });

    // ListBox row click handler
    let win_row = window.downgrade();
    let loop_row = main_loop.clone();
    let items_row = current_items.clone();
    list_box.connect_row_activated(move |_list, row| {
        let idx = row.index();
        let item_opt = items_row
            .lock()
            .ok()
            .and_then(|items| items.get(idx as usize).cloned());

        if let Some(item) = item_opt {
            execute_omnibar_item(&item);
            if let Some(win) = win_row.upgrade() {
                win.close();
            }
            loop_row.quit();
        }
    });

    // Search query update
    let list_clone = list_box.clone();
    let apps_clone = cached_apps.clone();
    let items_store = current_items.clone();
    let cloud_search = fluid_cloud.clone();

    let update_results = move |query: &str| {
        // Clear list
        while let Some(child) = list_clone.first_child() {
            list_clone.remove(&child);
        }

        let new_items = generate_omnibar_items(query, &apps_clone);
        let count = new_items.len();
        if query.trim().is_empty() {
            cloud_search.pulse(
                &format!("{} hızlı komut & uygulama", count),
                FluidCloudTone::Info,
                false,
            );
        } else if count > 0 {
            cloud_search.pulse(
                &format!("{} eşleşme bulundu", count),
                FluidCloudTone::Success,
                false,
            );
        } else {
            cloud_search.pulse("Eşleşme bulunamadı", FluidCloudTone::Warning, false);
        }

        if let Ok(mut lock) = items_store.lock() {
            *lock = new_items.clone();
        }

        for (idx, item) in new_items.iter().enumerate() {
            let row = ListBoxRow::new();
            row.add_css_class("result-row");

            let row_box = GtkBox::new(Orientation::Horizontal, 14);
            row_box.set_hexpand(true);

            // Squircle Living Flow Icon
            let icon = resolve_omnibar_icon(item.icon_name.as_deref(), 32);
            row_box.append(&icon);

            // Text details
            let text_box = GtkBox::new(Orientation::Vertical, 2);
            text_box.set_hexpand(true);

            let title_lbl = Label::new(Some(&item.title));
            title_lbl.add_css_class("result-title");
            title_lbl.set_halign(gtk4::Align::Start);
            text_box.append(&title_lbl);

            let subtitle_lbl = Label::new(Some(&item.subtitle));
            subtitle_lbl.add_css_class("result-subtitle");
            subtitle_lbl.set_halign(gtk4::Align::Start);
            text_box.append(&subtitle_lbl);

            row_box.append(&text_box);

            // Badge
            let badge_lbl = Label::new(Some(&item.badge));
            badge_lbl.add_css_class("result-badge");
            badge_lbl.set_valign(gtk4::Align::Center);
            row_box.append(&badge_lbl);

            row.set_child(Some(&row_box));
            list_clone.append(&row);

            if idx == 0 {
                list_clone.select_row(Some(&row));
            }
        }
    };

    // Initial populate
    update_results("");

    let update_box = update_results.clone();
    entry.connect_changed(move |e| {
        update_box(&e.text());
    });

    window.present();
    entry.grab_focus();
}

fn execute_omnibar_item(item: &OmnibarItem) {
    let _ = crate::delight::play_acoustic_feedback("click");
    match &item.item_type {
        OmnibarItemType::App(app) => {
            println!("Launching application: {} ({})", app.name, app.exec);
            let mut parts = app.exec.split_whitespace();
            if let Some(cmd) = parts.next() {
                // Strip freedesktop %u, %f flags
                let args: Vec<&str> = parts.filter(|a| !a.starts_with('%')).collect();
                let _ = Command::new(cmd)
                    .args(&args)
                    .spawn();
            }
        }
        OmnibarItemType::Calculation(_, val) => {
            let res_str = format!("{}", val);
            println!("Calculation copied: {}", res_str);
            let _ = Command::new("wl-copy").arg(&res_str).spawn();
            let _ = Command::new("notify-send")
                .args(["-a", "SolarUI Omnibar", "Sonuç Panoya Kopyalandı", &res_str])
                .spawn();
        }
        OmnibarItemType::Conversion(_, val) => {
            println!("Conversion copied: {}", val);
            let _ = Command::new("wl-copy").arg(val).spawn();
            let _ = Command::new("notify-send")
                .args(["-a", "SolarUI Omnibar", "Dönüştürme Panoya Kopyalandı", val])
                .spawn();
        }
        OmnibarItemType::Clipboard(raw_entry, text) => {
            println!("Copying to clipboard: {}", text);
            let is_cliphist = raw_entry.split('\t').next().map(|s| s.chars().all(|c| c.is_ascii_digit())).unwrap_or(false);
            let mut copied = false;
            if is_cliphist {
                if let Ok(mut child) = Command::new("cliphist")
                    .arg("decode")
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .spawn()
                {
                    use std::io::Write;
                    if let Some(mut stdin) = child.stdin.take() {
                        let _ = stdin.write_all(raw_entry.as_bytes());
                    }
                    if let Ok(output) = child.wait_with_output() {
                        if output.status.success() && !output.stdout.is_empty() {
                            if let Ok(mut copy_proc) = Command::new("wl-copy")
                                .stdin(std::process::Stdio::piped())
                                .spawn()
                            {
                                if let Some(mut cp_in) = copy_proc.stdin.take() {
                                    let _ = cp_in.write_all(&output.stdout);
                                }
                                let _ = copy_proc.wait();
                                copied = true;
                            }
                        }
                    }
                }
            }

            if !copied {
                if let Ok(mut copy_proc) = Command::new("wl-copy")
                    .stdin(std::process::Stdio::piped())
                    .spawn()
                {
                    use std::io::Write;
                    if let Some(mut cp_in) = copy_proc.stdin.take() {
                        let _ = cp_in.write_all(text.as_bytes());
                    }
                    let _ = copy_proc.wait();
                }
            }

            let preview_short = if text.len() > 50 {
                format!("{}...", &text[..50])
            } else {
                text.clone()
            };
            let _ = Command::new("notify-send")
                .args(["-a", "SolarUI Omnibar", "Pano Kopyalandı", &preview_short])
                .spawn();
        }
        OmnibarItemType::ProcessKill(pid, name) => {
            println!("Killing process: {} (PID: {})", name, pid);
            let _ = Command::new("sh")
                .args(["-c", &format!("kill -9 {pid} 2>/dev/null")])
                .status();
            let _ = Command::new("notify-send")
                .args(["-a", "SolarUI Omnibar", "İşlem Sonlandırıldı", &format!("{} (PID: {})", name, pid)])
                .spawn();
        }
        OmnibarItemType::SystemAction(_, _, cmd) => {
            println!("Executing system action: {}", cmd);
            let _ = Command::new("sh").args(["-c", cmd]).spawn();
        }
        OmnibarItemType::WebSearch(query, url) => {
            println!("Opening web search for '{}': {}", query, url);
            let _ = Command::new("xdg-open").arg(url).spawn();
        }
        OmnibarItemType::AiQuery(query) => {
            println!("Opening AI query for '{}'", query);
            let encoded = url_encode_query(query);
            let search_url = format!("https://duckduckgo.com/?q={}&ia=chat", encoded);
            let _ = Command::new("xdg-open").arg(&search_url).spawn();
        }
    }
}

fn url_encode_query(input: &str) -> String {
    let mut encoded = String::new();
    for b in input.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(b as char);
            }
            b' ' => encoded.push('+'),
            _ => {
                encoded.push_str(&format!("%{:02X}", b));
            }
        }
    }
    encoded
}

struct ClipboardCache {
    last_fetched: std::time::Instant,
    is_fetching: bool,
    items: Vec<(String, String, String)>, // (raw_line, id_str, preview)
}

static CLIPBOARD_STORE: std::sync::Mutex<Option<ClipboardCache>> = std::sync::Mutex::new(None);

fn trigger_clipboard_prefetch() {
    let should_fetch = {
        if let Ok(mut guard) = CLIPBOARD_STORE.lock() {
            if let Some(ref mut cache) = *guard {
                if !cache.is_fetching && cache.last_fetched.elapsed() > std::time::Duration::from_secs(3) {
                    cache.is_fetching = true;
                    true
                } else {
                    false
                }
            } else {
                *guard = Some(ClipboardCache {
                    last_fetched: std::time::Instant::now() - std::time::Duration::from_secs(60),
                    is_fetching: true,
                    items: Vec::new(),
                });
                true
            }
        } else {
            false
        }
    };

    if should_fetch {
        std::thread::spawn(|| {
            let mut new_items = Vec::new();

            // 1. Try cliphist list
            if let Ok(out) = Command::new("cliphist").arg("list").output() {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    for line in s.lines() {
                        if line.trim().is_empty() {
                            continue;
                        }
                        let parts: Vec<&str> = line.splitn(2, '\t').collect();
                        let (id_str, preview) = if parts.len() == 2 {
                            (parts[0], parts[1])
                        } else {
                            ("", line)
                        };
                        new_items.push((line.to_string(), id_str.to_string(), preview.to_string()));
                        if new_items.len() >= 50 {
                            break;
                        }
                    }
                }
            }

            // 2. If no items from cliphist, check active clipboard via wl-paste
            if new_items.is_empty() {
                if let Ok(out) = Command::new("wl-paste").output() {
                    if out.status.success() {
                        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                        if !text.is_empty() {
                            new_items.push((text.clone(), String::new(), text));
                        }
                    }
                }
            }

            if let Ok(mut guard) = CLIPBOARD_STORE.lock() {
                *guard = Some(ClipboardCache {
                    last_fetched: std::time::Instant::now(),
                    is_fetching: false,
                    items: new_items,
                });
            }
        });
    }
}

fn scan_clipboard_items(filter: &str, limit: usize) -> Vec<OmnibarItem> {
    trigger_clipboard_prefetch();

    let mut items = Vec::new();
    let q_lower = filter.trim().to_lowercase();

    if let Ok(guard) = CLIPBOARD_STORE.lock() {
        if let Some(ref cache) = *guard {
            for (raw_line, id_str, preview) in &cache.items {
                if q_lower.is_empty() || preview.to_lowercase().contains(&q_lower) {
                    let title = if preview.len() > 65 {
                        format!("{}...", &preview[..65])
                    } else {
                        preview.to_string()
                    };

                    let subtitle = if !id_str.is_empty() {
                        format!("Pano Kaydı #{} • Seçmek için Enter", id_str)
                    } else {
                        "Pano Kaydı • Seçmek için Enter".to_string()
                    };

                    items.push(OmnibarItem {
                        title,
                        subtitle,
                        badge: "PANO".to_string(),
                        icon_name: Some("edit-paste".to_string()),
                        item_type: OmnibarItemType::Clipboard(raw_line.clone(), preview.clone()),
                    });

                    if items.len() >= limit {
                        break;
                    }
                }
            }
        }
    }

    items
}

fn generate_omnibar_items(raw_query: &str, apps: &[AppInfo]) -> Vec<OmnibarItem> {
    let query = raw_query.trim();
    let mut items = Vec::new();
    let q_lower = query.to_lowercase();

    // 0. Pano Geçmişi (Clipboard History) - cb, pano, clip prefixes
    let is_clipboard_prefix = q_lower.starts_with("cb") || q_lower.starts_with("pano") || q_lower.starts_with("clip");
    if is_clipboard_prefix {
        let filter = if q_lower.starts_with("cb ") {
            &query[3..]
        } else if q_lower.starts_with("cb") {
            &query[2..]
        } else if q_lower.starts_with("pano ") {
            &query[5..]
        } else if q_lower.starts_with("pano") {
            &query[4..]
        } else if q_lower.starts_with("clip ") {
            &query[5..]
        } else if q_lower.starts_with("clip") {
            &query[4..]
        } else {
            ""
        };

        let clip_items = scan_clipboard_items(filter, 20);
        items.extend(clip_items);
    }

    // 1. Math calculation check
    if query.starts_with('=') || query.chars().any(|c| "+-*/^%".contains(c)) && query.chars().any(|c| c.is_ascii_digit()) {
        let clean = query.trim_start_matches('=').trim();
        if let Some(result) = evaluate_simple_math(clean) {
            items.push(OmnibarItem {
                title: format!("= {}", result),
                subtitle: format!("Matematiksel Hesaplama: {}", clean),
                badge: "HESAPLAMA".to_string(),
                icon_name: Some("accessories-calculator".to_string()),
                item_type: OmnibarItemType::Calculation(clean.to_string(), result),
            });
        }
    }

    // 2. Unit, Currency & Crypto converter check
    if query.contains(" to ") || query.contains(" in ") || query.contains("->") || query.chars().any(|c| "$€₺£".contains(c)) || query.split_whitespace().count() == 3 {
        if let Some((title, res_str)) = evaluate_units(query) {
            items.push(OmnibarItem {
                title,
                subtitle: format!("Birim ve Kur Çevirisi: {}", query),
                badge: "ÇEVİRİ".to_string(),
                icon_name: Some("accessories-calculator".to_string()),
                item_type: OmnibarItemType::Conversion(query.to_string(), res_str),
            });
        }
    }

    // 3. Process killer check
    if query.starts_with("kill ") || query.starts_with("/kill ") {
        let proc_query = query.trim_start_matches("/kill ").trim_start_matches("kill ").trim().to_lowercase();
        let running_procs = scan_running_processes(&proc_query);
        for (pid, name) in running_procs.into_iter().take(5) {
            items.push(OmnibarItem {
                title: format!("Görevi Sonlandır: {} (PID: {})", name, pid),
                subtitle: "Enter tuşuna basarak süreci derhal kapatın (SIGKILL)".to_string(),
                badge: "SÜREÇ".to_string(),
                icon_name: Some("process-stop".to_string()),
                item_type: OmnibarItemType::ProcessKill(pid, name),
            });
        }
    }

    // 4. System quick actions
    let sys_commands = [
        ("store", "FireHub Uygulama Mağazası", "Portadora (.blz) ve Flathub uygulama mağazasını aç", "firehub", "firehub"),
        ("install", "BlazeOS Sistem Kurucusu (Solar Installer)", "BlazeOS'u sabit diske grafiksel sihirbaz ile kur", "solar-shell installer", "solar-installer"),
        ("settings", "SolarUI Masaüstü Ayarları", "Kontrol paneli, kabuk motoru ve görev çubuğu", "solar-shell settings", "solar-settings"),
        ("welcome", "BlazeOS Karşılama & Rehber Merkezi", "Kısayol rehberi, kabuk seçici ve sistem araçları", "solar-shell welcome", "solar-welcome"),
        ("game", "Blaze GameZone Tam Ekran Oyun Kabuğu", "Steam Deck / Xbox UI Konsol Modunu ve Proton-GE Yöneticisini Başlat", "solar-shell gamezone", "solar-gamezone"),
        ("berp kurtarma", "Blaze Acil Kurtarma & Zaman Makinesi (BERP)", "Kurtarma, Portadora Doğrulama ve Donanım Denetim Konsolunu Başlat", "alacritty -e blaze-recovery", "blaze-recovery"),
        ("konami", "Blaze SolarEvolution Retro Modu (Easter Egg)", "80'ler CRT ve Matrix atmosferini tetikle", "solar-shell konami", "solar-gamezone"),
        ("season", "Mevsimsel Atmosfer ve Renk Teması", "Gündönümü ve ekinoks renk tonunu göster", "solar-shell season", "solar-settings"),
        ("theme", "Masaüstü Kabuk Motorunu Değiştir", "Noctalia, Caelestia ve end4-pC arasında geçiş yap", "solar-shell settings", "solar-settings"),
        ("ekran", "Ekran Çözünürlüğü ve Bağımsız DPI Ölçeği", "Çoklu monitör ve arayüz boyutlandırma ayarları", "solar-shell settings", "solar-settings"),
        ("pano", "Pano Geçmişi Yöneticisi", "Kopyalanan metinleri ve panoyu filtrele (cb)", "solar-shell omnibar", "edit-paste"),
        ("lock", "Ekranı Kilitle", "Oturumu güvenle kilitle", "solar-lock", "system-lock-screen"),
        ("reboot", "Sistemi Yeniden Başlat", "Bilgisayarı baştan başlat", "systemctl reboot", "system-reboot"),
        ("power", "Bilgisayarı Kapat", "Sistemi güvenle kapat", "systemctl poweroff", "system-shutdown"),
    ];

    for (cmd_id, title, desc, action, icon) in sys_commands {
        if query.is_empty() || cmd_id.contains(&q_lower) || title.to_lowercase().contains(&q_lower) {
            items.push(OmnibarItem {
                title: title.to_string(),
                subtitle: desc.to_string(),
                badge: "SİSTEM".to_string(),
                icon_name: Some(icon.to_string()),
                item_type: OmnibarItemType::SystemAction(cmd_id.to_string(), title.to_string(), action.to_string()),
            });
        }
    }

    // 5. Desktop Application Search (Fuzzy)
    let q_lower = query.to_lowercase();
    for app in apps {
        let name_match = app.name.to_lowercase().contains(&q_lower);
        let comment_match = app.comment.as_deref().unwrap_or("").to_lowercase().contains(&q_lower);
        let exec_match = app.exec.to_lowercase().contains(&q_lower);

        if query.is_empty() || name_match || comment_match || exec_match {
            let cat = app.categories.first().cloned().unwrap_or_else(|| "Uygulama".to_string());
            items.push(OmnibarItem {
                title: app.name.clone(),
                subtitle: app.comment.clone().unwrap_or_else(|| app.exec.clone()),
                badge: cat.to_uppercase(),
                icon_name: app.icon.clone().or_else(|| Some("application-x-executable".to_string())),
                item_type: OmnibarItemType::App(app.clone()),
            });
        }

        if items.len() >= 30 {
            break;
        }
    }

    // 5.5. Pano geçmişi eşleşmeleri (kullanıcı cb yazmasa bile eşleşenleri göster)
    if !is_clipboard_prefix && query.len() >= 3 {
        let clip_matches = scan_clipboard_items(query, 3);
        items.extend(clip_matches);
    }

    // 6. Web and AI Search Integration
    if !query.is_empty() {
        let cfg = solar_common::SolarConfig::load();
        if cfg.omnibar.enable_web_search {
            let encoded = url_encode_query(query);
            let search_url = match cfg.omnibar.search_engine.as_str() {
                "Google" => format!("https://www.google.com/search?q={}", encoded),
                "Brave" => format!("https://search.brave.com/search?q={}", encoded),
                "Bing" => format!("https://www.bing.com/search?q={}", encoded),
                _ => format!("https://duckduckgo.com/?q={}", encoded),
            };

            items.push(OmnibarItem {
                title: format!("Web'de Ara ({}): \"{}\"", cfg.omnibar.search_engine, query),
                subtitle: format!("Varsayılan tarayıcıda {} ile sonuçları görüntüle", cfg.omnibar.search_engine),
                badge: "WEB".to_string(),
                icon_name: Some("applications-internet".to_string()),
                item_type: OmnibarItemType::WebSearch(query.to_string(), search_url),
            });
        }

        if !cfg.omnibar.ai_api_key.trim().is_empty() {
            items.push(OmnibarItem {
                title: format!("Yapay Zekaya Sor: \"{}\"", query),
                subtitle: "Gemini / OpenAI modeli üzerinden anında sorgula".to_string(),
                badge: "AI".to_string(),
                icon_name: Some("system-help".to_string()),
                item_type: OmnibarItemType::AiQuery(query.to_string()),
            });
        }
    }

    items
}

fn evaluate_simple_math(expr: &str) -> Option<f64> {
    let clean = expr.replace(' ', "");
    if clean.is_empty() {
        return None;
    }

    // Check functions like sqrt(X)
    if clean.starts_with("sqrt(") && clean.ends_with(')') {
        let inner = &clean[5..clean.len() - 1];
        let val = inner.parse::<f64>().ok()?;
        return Some(val.sqrt());
    }

    // Basic operator scan
    for op in ['+', '-', '*', '/', '^', '%'] {
        if let Some(pos) = clean.rfind(op) {
            if pos == 0 {
                continue;
            }
            let left_str = &clean[..pos];
            let right_str = &clean[pos + 1..];
            let left = left_str.parse::<f64>().ok().or_else(|| evaluate_simple_math(left_str))?;
            let right = right_str.parse::<f64>().ok().or_else(|| evaluate_simple_math(right_str))?;

            return match op {
                '+' => Some(left + right),
                '-' => Some(left - right),
                '*' => Some(left * right),
                '/' => if right != 0.0 { Some(left / right) } else { None },
                '^' => Some(left.powf(right)),
                '%' => Some(left % right),
                _ => None,
            };
        }
    }

    clean.parse::<f64>().ok()
}

fn evaluate_units(query: &str) -> Option<(String, String)> {
    let mut q = query.to_lowercase();
    // Normalize currency symbols
    q = q.replace('$', " usd ");
    q = q.replace('€', " eur ");
    q = q.replace('₺', " try ");
    q = q.replace('£', " gbp ");

    let parts: Vec<&str> = q.split_whitespace().collect();
    if parts.len() < 3 {
        return None;
    }

    let val = parts[0].parse::<f64>().ok()?;
    let from_unit = parts[1];
    let to_unit = if parts.len() >= 4 && (parts[2] == "to" || parts[2] == "in" || parts[2] == "->" || parts[2] == "=") {
        parts[3]
    } else if parts.len() == 3 {
        parts[2]
    } else {
        parts[parts.len() - 1]
    };

    // Standard offline conversion rates
    // Currencies
    if from_unit == "usd" && to_unit == "try" {
        let res = val * 38.50;
        return Some((format!("{:.2} TRY (TL)", res), format!("{:.2}", res)));
    }
    if from_unit == "try" && to_unit == "usd" {
        let res = val / 38.50;
        return Some((format!("{:.2} USD ($)", res), format!("{:.2}", res)));
    }
    if from_unit == "eur" && to_unit == "try" {
        let res = val * 42.20;
        return Some((format!("{:.2} TRY (TL)", res), format!("{:.2}", res)));
    }
    if from_unit == "try" && to_unit == "eur" {
        let res = val / 42.20;
        return Some((format!("{:.2} EUR", res), format!("{:.2}", res)));
    }
    if from_unit == "gbp" && to_unit == "try" {
        let res = val * 49.80;
        return Some((format!("{:.2} TRY (TL)", res), format!("{:.2}", res)));
    }
    if from_unit == "try" && to_unit == "gbp" {
        let res = val / 49.80;
        return Some((format!("{:.2} GBP", res), format!("{:.2}", res)));
    }
    if from_unit == "eur" && to_unit == "usd" {
        let res = val * 1.096;
        return Some((format!("{:.2} USD ($)", res), format!("{:.2}", res)));
    }
    if from_unit == "usd" && to_unit == "eur" {
        let res = val / 1.096;
        return Some((format!("{:.2} EUR", res), format!("{:.2}", res)));
    }

    // Crypto
    if (from_unit == "btc" || from_unit == "bitcoin") && to_unit == "usd" {
        let res = val * 95000.0;
        return Some((format!("{:.2} USD ($)", res), format!("{:.2}", res)));
    }
    if from_unit == "usd" && (to_unit == "btc" || to_unit == "bitcoin") {
        let res = val / 95000.0;
        return Some((format!("{:.6} BTC", res), format!("{:.6}", res)));
    }
    if (from_unit == "btc" || from_unit == "bitcoin") && to_unit == "try" {
        let res = val * 95000.0 * 38.50;
        return Some((format!("{:.2} TRY (TL)", res), format!("{:.2}", res)));
    }
    if (from_unit == "eth" || from_unit == "ethereum") && to_unit == "usd" {
        let res = val * 2750.0;
        return Some((format!("{:.2} USD ($)", res), format!("{:.2}", res)));
    }
    if from_unit == "usd" && (to_unit == "eth" || to_unit == "ethereum") {
        let res = val / 2750.0;
        return Some((format!("{:.5} ETH", res), format!("{:.5}", res)));
    }
    if (from_unit == "eth" || from_unit == "ethereum") && to_unit == "try" {
        let res = val * 2750.0 * 38.50;
        return Some((format!("{:.2} TRY (TL)", res), format!("{:.2}", res)));
    }
    if (from_unit == "sol" || from_unit == "solana") && to_unit == "usd" {
        let res = val * 190.0;
        return Some((format!("{:.2} USD ($)", res), format!("{:.2}", res)));
    }
    if (from_unit == "sol" || from_unit == "solana") && to_unit == "try" {
        let res = val * 190.0 * 38.50;
        return Some((format!("{:.2} TRY (TL)", res), format!("{:.2}", res)));
    }

    // Precious metals
    if (from_unit == "gold" || from_unit == "xau" || from_unit == "ons") && to_unit == "usd" {
        let res = val * 2700.0;
        return Some((format!("{:.2} USD ($)", res), format!("{:.2}", res)));
    }
    if (from_unit == "gold" || from_unit == "altin" || from_unit == "gram") && to_unit == "try" {
        let res = val * 3350.0;
        return Some((format!("{:.2} TRY (TL)", res), format!("{:.2}", res)));
    }

    // Distance
    if from_unit == "km" && (to_unit == "mi" || to_unit == "miles") {
        let res = val * 0.621371;
        return Some((format!("{:.2} Mil", res), format!("{:.2}", res)));
    }
    if (from_unit == "mi" || from_unit == "miles") && to_unit == "km" {
        let res = val * 1.60934;
        return Some((format!("{:.2} km", res), format!("{:.2}", res)));
    }

    // Temperature
    if from_unit == "c" && to_unit == "f" {
        let res = (val * 9.0 / 5.0) + 32.0;
        return Some((format!("{:.1} °F", res), format!("{:.1}", res)));
    }
    if from_unit == "f" && to_unit == "c" {
        let res = (val - 32.0) * 5.0 / 9.0;
        return Some((format!("{:.1} °C", res), format!("{:.1}", res)));
    }

    // Data sizes
    if from_unit == "gb" && to_unit == "mb" {
        let res = val * 1024.0;
        return Some((format!("{:.0} MB", res), format!("{:.0}", res)));
    }
    if from_unit == "mb" && to_unit == "gb" {
        let res = val / 1024.0;
        return Some((format!("{:.2} GB", res), format!("{:.2}", res)));
    }
    if from_unit == "tb" && to_unit == "gb" {
        let res = val * 1024.0;
        return Some((format!("{:.0} GB", res), format!("{:.0}", res)));
    }

    None
}

fn scan_running_processes(filter: &str) -> Vec<(u32, String)> {
    let mut procs = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(pid_str) = path.file_name().and_then(|n| n.to_str()) {
                if let Ok(pid) = pid_str.parse::<u32>() {
                    let comm_path = path.join("comm");
                    if let Ok(comm) = std::fs::read_to_string(comm_path) {
                        let name = comm.trim().to_string();
                        if filter.is_empty() || name.to_lowercase().contains(filter) {
                            procs.push((pid, name));
                        }
                    }
                }
            }
        }
    }
    procs.sort_by(|a, b| a.1.cmp(&b.1));
    procs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_evaluate_simple_math() {
        assert_eq!(evaluate_simple_math("25 * 1024"), Some(25600.0));
        assert_eq!(evaluate_simple_math("sqrt(144)"), Some(12.0));
        assert_eq!(evaluate_simple_math("100 / 4 + 15"), Some(40.0));
        assert_eq!(evaluate_simple_math("2 ^ 8"), Some(256.0));
    }

    #[test]
    fn test_evaluate_units() {
        let (title, res) = evaluate_units("100 usd in try").unwrap();
        assert!(title.contains("TRY"));
        assert_eq!(res, "3850.00");

        let (title_btc, res_btc) = evaluate_units("1 btc to usd").unwrap();
        assert!(title_btc.contains("USD"));
        assert_eq!(res_btc, "95000.00");

        let (title_eth, res_eth) = evaluate_units("2 eth to usd").unwrap();
        assert!(title_eth.contains("USD"));
        assert_eq!(res_eth, "5500.00");

        let (title_km, _) = evaluate_units("50 km in miles").unwrap();
        assert!(title_km.contains("Mil"));

        let (title_gb, _) = evaluate_units("16 gb in mb").unwrap();
        assert!(title_gb.contains("16384 MB"));
    }
}

