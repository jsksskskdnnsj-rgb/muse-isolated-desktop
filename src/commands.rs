#![allow(non_snake_case, non_camel_case_types)]

//! Deferred command & titlebar action dispatch for `PipDesktop`.
//! Keeps every modal menu and dialog borrow-safe (always ends `state_mut(hwnd)` before opening).

use crate::com_rdp;
use crate::dialogs;
use crate::ini_store::IniStore;
use crate::main_window::{WM_DEFERRED_CMD, state_mut};
use crate::model::PRESETS;
use crate::new_page;
use crate::popovers::ToastKind;
use crate::strings::t;
use crate::system_state;
use crate::tab_strip::TitlebarAction;
use crate::theme;
use crate::ui_widgets::{MenuItem, show_popup_menu};
use crate::win32::{
    ClientToScreen, GetCursorPos, GetTickCount64, HWND, IsZoomed, MB_ICONINFORMATION, MB_OK,
    POINT, PostMessageW, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SendMessageW, ShowWindow,
    WM_CLOSE, copy_text_to_clipboard, current_exe_dir, current_username, msg_box,
};

pub(crate) const CMD_OPEN_DIAGNOSTICS: usize = 1;
pub(crate) const CMD_OPEN_PROFILE_MANAGER: usize = 2;
pub(crate) const CMD_NEW_TAB_PROMPT_PROFILE: usize = 3;
const CMD_DISABLE_CHILD_UAC: usize = 4;
pub(crate) const CMD_SHOW_ACTIONS_MENU: usize = 5;
pub(crate) const CMD_TRIGGER_RESTART: usize = 6;
pub(crate) const CMD_EXIT_APP: usize = 7;
const CMD_SHOW_BRAND_MENU: usize = 8;
const CMD_SHOW_HEALTH_MENU: usize = 9;
const CMD_SHOW_RES_MENU: usize = 10;
const CMD_SHOW_ALERT: usize = 12;
const CMD_SHOW_TAB_OVERFLOW: usize = 13;
const CMD_SHOW_SESSION_COMPACT: usize = 14;
const CMD_SHOW_TAB_CTX: usize = 15;

pub(crate) fn post_alert(hwnd: HWND) {
    unsafe { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_SHOW_ALERT, 0); }
}

pub(crate) unsafe fn handle_titlebar_action(hwnd: HWND, act: TitlebarAction) {
    match act {
        TitlebarAction::None => {}
        TitlebarAction::BrandMenu => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_SHOW_BRAND_MENU, 0); }
        TitlebarAction::SelectTab(id) => if let Some(st) = state_mut(hwnd) { st.switch_to_tab(id); },
        TitlebarAction::CloseTab(id) => if let Some(st) = state_mut(hwnd) { st.close_tab(id); },
        TitlebarAction::TabContextMenu(id) => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_SHOW_TAB_CTX, id as isize); }
        TitlebarAction::TabOverflowMenu => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_SHOW_TAB_OVERFLOW, 0); }
        TitlebarAction::NewTab => if let Some(st) = state_mut(hwnd) { st.open_new_page_tab(); },
        TitlebarAction::NewWindow => if let Some(st) = state_mut(hwnd) {
            let p = st.find_next_window_profile();
            st.launch_profile_window(&p, false, None, None, None);
        },
        TitlebarAction::SessionCompactMenu => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_SHOW_SESSION_COMPACT, 0); }
        TitlebarAction::SessionResMenu => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_SHOW_RES_MENU, 0); }
        TitlebarAction::SessionLock => if let Some(st) = state_mut(hwnd) { st.toggle_input_lock(); },
        TitlebarAction::SessionGhost => if let Some(st) = state_mut(hwnd) { let n = !st.ghost_on; st.apply_ghost_mode(n); },
        TitlebarAction::SessionMini => if let Some(st) = state_mut(hwnd) { let n = !st.is_mini_mode; st.toggle_mini_mode(n); },
        TitlebarAction::SessionDisconnect => if let Some(st) = state_mut(hwnd) {
            let id = st.active_tab_id;
            st.disconnect_tab(id, true, true, false);
            st.reset_tab_to_new_page(id);
            st.switch_to_tab(id);
        },
        TitlebarAction::HealthMenu => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_SHOW_HEALTH_MENU, 0); }
        TitlebarAction::ToggleTheme => if let Some(st) = state_mut(hwnd) { let n = !theme::is_dark(); st.set_dark_theme(n); },
        TitlebarAction::ToggleOptions => if let Some(st) = state_mut(hwnd) {
            if !st.prefs_visible && GetTickCount64().saturating_sub(st.prefs_closed_at) < 220 {
                return;
            }
            let n = !st.prefs_visible;
            st.toggle_prefs_popover(n);
        },
        TitlebarAction::MinimizeToTray => if let Some(st) = state_mut(hwnd) { st.minimize_to_tray(); },
        TitlebarAction::WinMinimize => if let Some(st) = state_mut(hwnd) {
            if st.switches[crate::main_window::Sw::TRAYMIN].checked && st.tray_added {
                st.minimize_to_tray();
            } else {
                ShowWindow(hwnd, SW_MINIMIZE);
            }
        },
        TitlebarAction::WinMaximize => {
            ShowWindow(hwnd, if IsZoomed(hwnd) != 0 { SW_RESTORE } else { SW_MAXIMIZE });
        }
        TitlebarAction::WinClose => { PostMessageW(hwnd, WM_CLOSE, 0, 0); }
    }
}

unsafe fn apply_res_index(hwnd: HWND, idx: usize) {
    if let Some(st) = state_mut(hwnd) {
        if let Some(tab) = st.active_tab_mut() {
            if tab.connected_state == 1 && tab.rdp_dispatch != 0 {
                let (tw, th) = PRESETS[idx];
                if com_rdp::rdp_update_display_settings(tab.rdp_dispatch, tw, th).is_ok() { tab.res_index = idx; }
            } else { tab.res_index = idx; }
        }
        st.invalidate_chrome();
    }
}

unsafe fn restart_tab(hwnd: HWND, id: u32) {
    if let Some(st) = state_mut(hwnd) {
        if st.tabs.iter().any(|t| t.id == id && !t.is_new_page) {
            let was_c = st.tab_by_id_mut(id).map(|t| { t.reconnect_attempts = 0; t.active_child_session_mode }).unwrap_or(false);
            st.disconnect_tab(id, true, true, true);
            if was_c { system_state::logoff_existing_child_session(1500); }
            st.connect_tab(id);
        }
    }
}

pub(crate) unsafe fn handle_deferred_cmd(hwnd: HWND, cmd: usize, lp: isize) {
    match cmd {
        CMD_SHOW_BRAND_MENU => {
            let Some((ax, ay)) = state_mut(hwnd).map(|st| st.tab_strip.brand_anchor()) else { return };
            let mut pt = POINT { x: ax, y: ay + 2 }; ClientToScreen(hwnd, &mut pt);
            let items = [
                MenuItem::item(1, t("新建工作页 (Tab)", "New Workspace Tab"), false),
                MenuItem::item(2, t("新建独立窗口", "New Window"), false),
                MenuItem::item(3, t("管理已保存预设...", "Manage Profiles..."), false),
                MenuItem::separator(),
                MenuItem::item(4, t("打开程序目录", "Open App Folder"), false),
                MenuItem::danger_item(5, t("彻底退出程序", "Exit Completely")),
            ];
            if let Some(pick) = show_popup_menu(hwnd, pt.x, pt.y, 196, &items) {
                match pick {
                    1 => if let Some(st) = state_mut(hwnd) { st.open_new_page_tab(); },
                    2 => if let Some(st) = state_mut(hwnd) {
                        let p = st.find_next_window_profile();
                        st.launch_profile_window(&p, false, None, None, None);
                    },
                    3 => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_OPEN_PROFILE_MANAGER, 0); }
                    4 => { let _ = std::process::Command::new("explorer.exe").arg(current_exe_dir()).spawn(); }
                    5 => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_EXIT_APP, 0); }
                    _ => {}
                }
            }
        }
        CMD_SHOW_TAB_OVERFLOW => {
            let Some((ax, ay, entries, has_closed)) = state_mut(hwnd).map(|st| {
                let (ax, ay) = st.tab_strip.overflow_anchor();
                let entries: Vec<(u32, String, bool, bool)> = st.tabs.iter().map(|tab| {
                    let lbl = if tab.connected_state == 1 { format!("● {}", tab.title) } else { tab.title.clone() };
                    (tab.id, lbl, tab.id == st.active_tab_id, !tab.is_new_page)
                }).collect();
                (ax, ay, entries, !st.closed_tabs.is_empty())
            }) else { return };
            if entries.is_empty() { return; }
            let mut pt = POINT { x: ax - 160, y: ay + 2 }; ClientToScreen(hwnd, &mut pt);
            let mut items: Vec<MenuItem> = entries.iter().enumerate()
                .map(|(i, (_, lbl, act, _))| MenuItem::item(i + 1, lbl, *act))
                .collect();
            let reopen_id = entries.len() + 1;
            if has_closed {
                items.push(MenuItem::separator());
                items.push(MenuItem::item(reopen_id, t("重新打开已关闭标签页 (Ctrl+Shift+T)", "Reopen Closed Tab (Ctrl+Shift+T)"), false));
            }
            if let Some(pick) = show_popup_menu(hwnd, pt.x, pt.y, 220, &items) {
                if pick == reopen_id && has_closed {
                    if let Some(st) = state_mut(hwnd) { st.reopen_last_closed_tab(); }
                } else if let Some((id, _, _, _)) = entries.get(pick.wrapping_sub(1)) {
                    let id = *id;
                    if let Some(st) = state_mut(hwnd) { st.switch_to_tab(id); }
                }
            }
        }
        CMD_SHOW_TAB_CTX => {
            let tab_id = lp as u32;
            let Some((is_np, count, has_closed)) = state_mut(hwnd).and_then(|st| {
                let tab = st.tabs.iter().find(|t| t.id == tab_id)?;
                Some((tab.is_new_page, st.tabs.len(), !st.closed_tabs.is_empty()))
            }) else { return };
            let mut pt = POINT::default(); GetCursorPos(&mut pt);
            let mut items = Vec::with_capacity(6);
            if !is_np {
                items.push(MenuItem::item(1, t("重启此桌面", "Restart Desktop"), false));
                items.push(MenuItem::item(2, t("断开会话回到新建页", "Disconnect to Launchpad"), false));
                items.push(MenuItem::separator());
            }
            items.push(MenuItem::item(3, t("关闭此标签页", "Close Tab"), false));
            if count > 1 {
                items.push(MenuItem::item(4, t("关闭其他标签页", "Close Other Tabs"), false));
            }
            if has_closed {
                items.push(MenuItem::separator());
                items.push(MenuItem::item(5, t("重新打开已关闭标签页", "Reopen Closed Tab"), false));
            }
            if let Some(pick) = show_popup_menu(hwnd, pt.x, pt.y, 200, &items) {
                match pick {
                    1 => restart_tab(hwnd, tab_id),
                    2 => if let Some(st) = state_mut(hwnd) {
                        st.disconnect_tab(tab_id, true, true, false);
                        st.reset_tab_to_new_page(tab_id);
                        if st.active_tab_id == tab_id { st.switch_to_tab(tab_id); }
                    },
                    3 => if let Some(st) = state_mut(hwnd) { st.close_tab(tab_id); },
                    4 => if let Some(st) = state_mut(hwnd) { st.close_other_tabs(tab_id); },
                    5 => if let Some(st) = state_mut(hwnd) { st.reopen_last_closed_tab(); },
                    _ => {}
                }
            }
        }
        CMD_SHOW_SESSION_COMPACT => {
            let Some((ax, ay, cur_res, locked, ghost)) = state_mut(hwnd).map(|st| {
                let (ax, ay) = st.tab_strip.compact_session_anchor();
                let (res, lk) = st.active_tab().map(|t| (t.res_index, t.lock_input)).unwrap_or((1, false));
                (ax, ay, res, lk, st.ghost_on)
            }) else { return };
            let mut pt = POINT { x: ax - 210, y: ay + 2 }; ClientToScreen(hwnd, &mut pt);
            let mut items: Vec<MenuItem> = PRESETS.iter().enumerate()
                .map(|(i, (w, h))| MenuItem::item(i + 1, &format!("{w}×{h}"), i == cur_res))
                .collect();
            items.push(MenuItem::separator());
            items.push(MenuItem::item(10, t("只读防误触 (Ctrl+Alt+L)", "Read-Only Lock (Ctrl+Alt+L)"), locked));
            items.push(MenuItem::item(11, t("幽灵穿透 (Ctrl+Alt+G)", "Ghost Mode (Ctrl+Alt+G)"), ghost));
            items.push(MenuItem::item(12, t("迷你画中画 (Ctrl+Alt+M)", "Mini PiP (Ctrl+Alt+M)"), false));
            items.push(MenuItem::item(13, t("重启当前桌面", "Restart Desktop"), false));
            items.push(MenuItem::danger_item(14, t("断开会话", "Disconnect Session")));
            if let Some(pick) = show_popup_menu(hwnd, pt.x, pt.y, 212, &items) {
                match pick {
                    1..=4 => apply_res_index(hwnd, pick - 1),
                    10 => if let Some(st) = state_mut(hwnd) { st.toggle_input_lock(); },
                    11 => if let Some(st) = state_mut(hwnd) { let n = !st.ghost_on; st.apply_ghost_mode(n); },
                    12 => if let Some(st) = state_mut(hwnd) { let n = !st.is_mini_mode; st.toggle_mini_mode(n); },
                    13 => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_TRIGGER_RESTART, 0); }
                    14 => if let Some(st) = state_mut(hwnd) {
                        let id = st.active_tab_id;
                        st.disconnect_tab(id, true, true, false);
                        st.reset_tab_to_new_page(id);
                        st.switch_to_tab(id);
                    },
                    _ => {}
                }
            }
        }
        CMD_SHOW_HEALTH_MENU => {
            let Some((ax, ay, ce, sr, stxt, sid, ntabs)) = state_mut(hwnd).map(|st| {
                st.refresh_system_cache();
                let (ax, ay) = st.tab_strip.health_anchor();
                (ax, ay, st.cached_child_enabled, st.cached_svc_running, st.cached_svc_text.clone(), st.cached_child_sid, st.tabs.len())
            }) else { return };
            let mut pt = POINT { x: ax - 210, y: ay + 2 }; ClientToScreen(hwnd, &mut pt);
            let sid_s = sid.map(|s| s.to_string()).unwrap_or_else(|| "-".into());
            let items = [
                MenuItem::item(1, &format!("{} {}", t("子会话:", "Child Session:"), if ce { t("已启用", "On") } else { t("未启用", "Off") }), ce),
                MenuItem::item(2, &format!("TermService: {stxt} · SID {sid_s}"), sr),
                MenuItem::item(3, &format!("{} {ntabs}", t("打开标签页:", "Open tabs:")), false),
                MenuItem::separator(),
                MenuItem::item(4, t("开启子会话支持 (UAC)", "Enable Child Session (UAC)"), false),
                MenuItem::item(5, t("打开环境诊断...", "Open Diagnostics..."), false),
            ];
            if let Some(pick) = show_popup_menu(hwnd, pt.x, pt.y, 224, &items) {
                match pick {
                    4 => {
                        let _ = system_state::run_elevated_action(hwnd, "--enable-child-session");
                        if let Some(st) = state_mut(hwnd) { st.refresh_system_cache(); st.invalidate_chrome(); }
                    }
                    5 => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_OPEN_DIAGNOSTICS, 0); }
                    _ => {}
                }
            }
        }
        CMD_SHOW_RES_MENU => {
            let Some((ax, ay, cur)) = state_mut(hwnd).map(|st| {
                let (ax, ay) = st.tab_strip.res_anchor();
                (ax, ay, st.active_tab().map(|t| t.res_index).unwrap_or(1))
            }) else { return };
            let mut pt = POINT { x: ax, y: ay }; ClientToScreen(hwnd, &mut pt);
            let items: Vec<MenuItem> = PRESETS.iter().enumerate()
                .map(|(i, (w, h))| MenuItem::item(i + 1, &format!("{w}×{h}"), i == cur))
                .collect();
            if let Some(pick) = show_popup_menu(hwnd, pt.x, pt.y, 136, &items) {
                apply_res_index(hwnd, pick - 1);
            }
        }
        CMD_TRIGGER_RESTART => {
            let id = state_mut(hwnd).and_then(|st| st.active_tab().filter(|t| !t.is_new_page).map(|t| t.id));
            if let Some(id) = id { restart_tab(hwnd, id); }
        }
        CMD_OPEN_DIAGNOSTICS => {
            let Some((hinst, icon)) = state_mut(hwnd).map(|st| (st.hinst, st.icons.window_icon)) else { return };
            dialogs::show_diagnostics_dialog(hwnd, hinst, icon, system_state::build_diagnostic_report);
        }
        CMD_DISABLE_CHILD_UAC => {
            let _ = system_state::run_elevated_action(hwnd, "--disable-child-session");
            if let Some(st) = state_mut(hwnd) { st.refresh_system_cache(); st.invalidate_chrome(); }
        }
        CMD_NEW_TAB_PROMPT_PROFILE => {
            let Some((hinst, def, payload)) = state_mut(hwnd).map(|st| {
                let pl = st.pending_profile_payload.take();
                let d = st.find_next_window_profile();
                (st.hinst, d, pl)
            }) else { return };
            // Borrow ended BEFORE modal dialog loop (zero re-entrant &mut AppWindowState aliasing)
            if let Some(name) = dialogs::show_prompt_profile_dialog(hwnd, hinst, &def) {
                if let Some(st) = state_mut(hwnd) {
                    st.ini.set_i32(&name, "Mode", 1);
                    if let Some(pl) = payload {
                        st.ini.set(&name, "RemoteHost", &pl.host);
                        if !pl.user.is_empty() { st.ini.set(&name, "RemoteUser", &pl.user); }
                        st.ini.set_i32(&name, "ResIndex", pl.res_index.min(PRESETS.len() - 1) as i32);
                    }
                    st.ini.save(false);
                    for tab in &st.tabs { if tab.new_page_hwnd != 0 { new_page::refresh_presets(tab.new_page_hwnd, &mut st.ini, true); } }
                    st.show_toast(&format!("{}: {name}", t("已保存预设", "Saved profile")), ToastKind::Success);
                }
            }
        }
        CMD_OPEN_PROFILE_MANAGER => {
            let Some((hinst, icon, cur_prof)) = state_mut(hwnd).map(|st| (st.hinst, st.icons.window_icon, st.opts.profile_name.clone())) else { return };
            let mut local_ini = IniStore::new(current_exe_dir().join("PipDesktop.ini"));
            let chosen = dialogs::show_profiles_dialog(hwnd, hinst, icon, &mut local_ini, &cur_prof);
            if let Some(st) = state_mut(hwnd) {
                st.ini.reload();
                for tab in &st.tabs { if tab.new_page_hwnd != 0 { new_page::refresh_presets(tab.new_page_hwnd, &mut st.ini, true); } }
                if let Some(p) = chosen { st.launch_profile_window(&p, true, None, None, None); }
            }
        }
        CMD_SHOW_ACTIONS_MENU => {
            let mut pt = POINT::default(); GetCursorPos(&mut pt);
            let user = current_username();
            let items = [
                MenuItem::item(1, t("打开子桌面开始菜单 (Win)", "Send Start Menu (Win)"), false),
                MenuItem::item(2, t("切换子桌面窗口 (AppSwitch)", "Send App Switcher"), false),
                MenuItem::item(3, t("打开子桌面通知中心", "Send Action Center"), false),
                MenuItem::separator(),
                MenuItem::item(4, &format!("{} ({user})", t("复制本机用户名", "Copy Username")), false),
                MenuItem::item(5, t("打开程序目录", "Open App Folder"), false),
                MenuItem::separator(),
                MenuItem::item(6, t("关闭系统子会话开关 (UAC)", "Disable Child Sessions (UAC)"), false),
                MenuItem::danger_item(7, t("彻底退出程序", "Exit Completely")),
            ];
            if let Some(pick) = show_popup_menu(hwnd, pt.x, pt.y, 224, &items) {
                match pick {
                    1..=3 => {
                        let d = state_mut(hwnd).and_then(|st| st.active_tab()).filter(|t| t.connected_state == 1).map(|t| t.rdp_dispatch).unwrap_or(0);
                        if d != 0 { let _ = com_rdp::rdp_send_remote_action(d, (pick + 2) as i32); }
                        else { msg_box(hwnd, t("请先连接桌面后再发送快捷操作。", "Connect to a desktop first."), "PipDesktop", MB_OK | MB_ICONINFORMATION); }
                    }
                    4 => {
                        copy_text_to_clipboard(&user);
                        if let Some(st) = state_mut(hwnd) { st.show_toast(&format!("{}: {user}", t("已复制用户名", "Copied username")), ToastKind::Success); }
                    }
                    5 => { let _ = std::process::Command::new("explorer.exe").arg(current_exe_dir()).spawn(); }
                    6 => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_DISABLE_CHILD_UAC, 0); }
                    7 => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_EXIT_APP, 0); }
                    _ => {}
                }
            }
        }
        CMD_SHOW_ALERT => {
            let alert = state_mut(hwnd).and_then(|st| st.pending_alerts.pop_front());
            if let Some((text, flags)) = alert {
                msg_box(hwnd, &text, "PipDesktop", flags);
            }
        }
        CMD_EXIT_APP => {
            if let Some(st) = state_mut(hwnd) { st.force_exit = true; }
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        _ => {}
    }
}
