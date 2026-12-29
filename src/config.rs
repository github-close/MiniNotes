use std::path::PathBuf;

use crate::keys::{self, Binding, KeyBindings};
use crate::util;

#[derive(Clone)]
pub struct Config {
    /// 全部键位（含全局热键：`keys::Action::ShowHide`，落盘为 hotkey_mods / hotkey_vk 两行）。
    /// 应用内快捷键每行 `kb_<操作>=<mods>,<vk>`，缺失或非法的行回落默认键位
    pub keys: KeyBindings,
    pub auto_hide: bool,
    pub autostart: bool,
    pub theme: String, // "light" / "dark" / "yellow" / "system"
    pub win_x: i32,
    pub win_y: i32,
    pub win_cx: i32,
    pub win_cy: i32,
    pub last_tab: usize,
    pub last_note: String,
    /// 笔记编辑区字体名（仅编辑器生效，其余界面固定 YaHei UI）
    pub ed_font: String,
    /// 笔记编辑区字号（像素字符高度，与界面字号的 px 口径一致）
    pub ed_size: i32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            keys: KeyBindings::default(), // 全局热键默认 Ctrl+Alt+N
            auto_hide: true,
            autostart: false,
            theme: "system".into(),
            win_x: -1, // -1 = 首次居中
            win_y: -1,
            win_cx: 720,
            win_cy: 540,
            last_tab: 1,
            last_note: String::new(),
            ed_font: "Microsoft YaHei UI".into(),
            ed_size: 12,
        }
    }
}

fn config_path() -> PathBuf {
    util::data_dir().join("config.ini")
}

impl Config {
    /// 全局热键（mods 不含 MOD_NOREPEAT，注册时由 hotkey::register 补上）
    pub fn hotkey(&self) -> Binding {
        self.keys.hotkey()
    }
}

/// 极简 key=value 解析，UTF-8
pub fn load() -> Config {
    let mut cfg = Config::default();
    let Ok(text) = std::fs::read_to_string(config_path()) else {
        return cfg;
    };
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        if k.starts_with("kb_") {
            // 快捷键行：非法的保留默认值，不影响其余配置
            if let Some((action, binding)) = keys::parse_line(k, v) {
                cfg.keys.set(action, binding);
            }
            continue;
        }
        match k {
            // 全局热键的两行各改各的，非法的那一行保留原值
            "hotkey_mods" | "hotkey_vk" => {
                let Ok(n) = v.parse::<u32>() else { continue };
                let mut b = cfg.hotkey();
                if k == "hotkey_mods" {
                    b.mods = n;
                } else {
                    b.vk = n;
                }
                cfg.keys.set(keys::Action::ShowHide, b);
            }
            "auto_hide" => cfg.auto_hide = v != "0",
            "autostart" => cfg.autostart = v != "0",
            "theme" => cfg.theme = v.to_string(),
            "win_x" => cfg.win_x = v.parse().unwrap_or(cfg.win_x),
            "win_y" => cfg.win_y = v.parse().unwrap_or(cfg.win_y),
            "win_cx" => cfg.win_cx = v.parse().unwrap_or(cfg.win_cx),
            "win_cy" => cfg.win_cy = v.parse().unwrap_or(cfg.win_cy),
            "last_tab" => cfg.last_tab = v.parse().unwrap_or(cfg.last_tab),
            "last_note" => cfg.last_note = v.to_string(),
            "ed_font" => {
                if !v.is_empty() {
                    cfg.ed_font = v.to_string();
                }
            }
            "ed_size" => {
                if let Ok(n) = v.parse::<i32>() {
                    cfg.ed_size = n.clamp(8, 72);
                }
            }
            _ => {}
        }
    }
    cfg
}

pub fn save(cfg: &Config) {
    let hk = cfg.hotkey();
    let text = format!(
        "hotkey_mods={}\nhotkey_vk={}\nauto_hide={}\nautostart={}\ntheme={}\nwin_x={}\nwin_y={}\nwin_cx={}\nwin_cy={}\nlast_tab={}\nlast_note={}\ned_font={}\ned_size={}\n",
        hk.mods,
        hk.vk,
        cfg.auto_hide as u8,
        cfg.autostart as u8,
        cfg.theme,
        cfg.win_x,
        cfg.win_y,
        cfg.win_cx,
        cfg.win_cy,
        cfg.last_tab,
        cfg.last_note,
        cfg.ed_font,
        cfg.ed_size,
    ) + &keys::config_lines(cfg.keys);
    let _ = std::fs::write(config_path(), text);
}
