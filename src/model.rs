use std::time::Instant;

pub const PRESETS: [(i32, i32); 4] = [(1280, 800), (1440, 900), (1600, 900), (1920, 1080)];
pub const PRESET_LABELS: [&str; 4] = ["1280×800", "1440×900", "1600×900", "1920×1080"];
pub const TIMER_MINUTES: [i32; 5] = [0, 15, 30, 60, 120];

pub const RDP_CLSIDS: [&str; 3] = [
    "{3f859aa3-c2d4-4faa-b0e4-fd0c9c4e5e3a}",
    "{a0c63c30-f08d-4ab4-907c-34905d770c7d}",
    "{8b918b82-7985-4c24-89df-c33ad2bbfbcd}",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IconBadgeState { Idle = 0, Connected = 1, Locked = 2, Ghost = 3 }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LaunchTargetKind { CurrentTab = 0, NewTab = 1, NewWindow = 2 }

#[derive(Clone, Debug)]
pub struct LaunchRequest {
    pub target_kind: LaunchTargetKind,
    pub profile_name: String,
    pub is_remote_mode: bool,
    pub remote_host: String,
    pub remote_user: String,
    pub res_index: usize,
}

pub struct TabSession {
    pub id: u32,
    pub profile_name: String,
    pub title: String,
    pub is_new_page: bool,

    pub is_remote_mode: bool,
    pub remote_host: String,
    pub remote_user: String,
    pub res_index: usize,
    pub timer_index: usize,
    pub mute_audio: bool,
    pub redirect_clipboard: bool,
    pub smart_sizing: bool,
    pub auto_reconnect: bool,
    pub lock_input: bool,

    /// Container HWND occupying the viewport when this tab is selected.
    pub container_hwnd: isize,
    /// Optional custom NewPageView child HWND when `is_new_page == true`.
    pub new_page_hwnd: isize,
    /// AtlAx host HWND inside container_hwnd.
    pub host_hwnd: isize,
    /// Retained COM IMsRdpClient / IDispatch pointer (AddRef'd) when connected.
    pub rdp_dispatch: usize,
    /// Retained ATL container IUnknown pointer so ATL keeps hosting the control cleanly.
    pub atl_container: usize,

    pub connected_state: i16,
    pub connecting_requested: bool,
    pub user_disconnecting: bool,
    pub active_child_session_mode: bool,
    pub connected_since: Option<Instant>,
    pub auto_disconnect_deadline: Option<Instant>,
    pub reconnect_attempts: u32,
}

impl TabSession {
    pub fn new(id: u32, profile_name: String, is_new_page: bool) -> Self {
        Self {
            id,
            profile_name,
            title: String::new(),
            is_new_page,
            is_remote_mode: false,
            remote_host: String::new(),
            remote_user: String::new(),
            res_index: 1,
            timer_index: 0,
            mute_audio: true,
            redirect_clipboard: true,
            smart_sizing: true,
            auto_reconnect: false,
            lock_input: false,
            container_hwnd: 0,
            new_page_hwnd: 0,
            host_hwnd: 0,
            rdp_dispatch: 0,
            atl_container: 0,
            connected_state: 0,
            connecting_requested: false,
            user_disconnecting: false,
            active_child_session_mode: false,
            connected_since: None,
            auto_disconnect_deadline: None,
            reconnect_attempts: 0,
        }
    }

    pub fn is_active_or_connecting(&self) -> bool {
        !self.is_new_page && (self.connected_state == 1 || self.connected_state == 2 || self.connecting_requested)
    }
}
