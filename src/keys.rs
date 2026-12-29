//! 快捷键的单一来源：有哪些操作、各自在哪个位置生效、默认键位、校验规则，以及
//! config.ini 行的读写。展示与录入在设置窗口的「快捷键」页（settings.rs）。
//!
//! 表的第一行是全局热键（`Scope::System`）：向系统注册，任何程序里都生效，落盘为
//! `hotkey_mods` / `hotkey_vk` 两行。其余是应用内快捷键（`kb_` 行），按键分发在
//! window::child_subclass 与待办列表的 wndproc：命中 → 投递给主窗口执行。
//!
//! 快捷键在按键时才查表，所以改完立即生效，不需要重启或重建控件。

use crate::hotkey;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN,
};

// 虚拟键码（u32：windows-sys 的 VK_* 是 u16，模式匹配里写不了 `as` 转换）
pub const VK_TAB: u32 = 0x09;
pub const VK_ESCAPE: u32 = 0x1B;
const VK_BACK: u32 = 0x08;
const VK_ENTER: u32 = 0x0D;
const VK_SPACE: u32 = 0x20;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_INSERT: u32 = 0x2D;
const VK_DELETE: u32 = 0x2E;
const VK_N: u32 = 0x4E;
const VK_F1: u32 = 0x70;
const VK_F2: u32 = 0x71;
const VK_F4: u32 = 0x73;
const VK_F12: u32 = 0x7B;
/// 输入法处理按键时，控件收到的是这个伪键码（VK_PROCESSKEY）而不是用户真正按下的键
pub const VK_PROCESSKEY: u32 = 0xE5;

/// 一组组合键：mods 为 MOD_ALT / MOD_CONTROL / MOD_SHIFT / MOD_WIN 的按位或（编码与
/// config.ini 的 hotkey_mods 一致），vk 为主键的虚拟键码。mods = 0 即不带修饰键
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub mods: u32,
    pub vk: u32,
}

impl Binding {
    pub const fn new(mods: u32, vk: u32) -> Self {
        Binding { mods, vk }
    }

    /// 文案与全局热键同一格式（hotkey::text）："Ctrl + Alt + N"、"Shift + Tab"
    pub fn text(self) -> String {
        hotkey::text(self.mods, self.vk)
    }
}

/// 快捷键生效的位置（应用内快捷键 = 焦点所在控件）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// 全局热键：向系统注册，任何程序里都生效，窗口隐藏时也能触发。不参与按键分发
    System,
    /// 窗口内任何位置都生效
    Global,
    /// 笔记页的正文编辑器
    Editor,
    /// 笔记页左侧列表
    NoteList,
    /// 待办页输入框
    TodoInput,
    /// 待办页列表
    TodoList,
}

impl Scope {
    /// 设置页上「位置」一列的文案
    pub fn caption(self) -> &'static str {
        match self {
            Scope::System => "全局",
            Scope::Global => "通用",
            Scope::Editor => "编辑器",
            Scope::NoteList => "笔记列表",
            Scope::TodoInput | Scope::TodoList => "待办页",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Action {
    /// 全局热键：唤起 / 隐藏主窗口
    ShowHide,
    Hide,
    NewNote,
    NotePrev,
    NoteNext,
    ToNoteList,
    ToNoteEditor,
    OpenNote,
    RenameNote,
    DeleteNote,
    AddTodo,
    ToggleTodo,
    DeleteTodo,
    COUNT,
}

impl Action {
    /// config.ini 行里的名字（`kb_<id>=<mods>,<vk>`）
    fn id(self) -> &'static str {
        match self {
            Action::ShowHide => "show_hide",
            Action::Hide => "hide",
            Action::NewNote => "new_note",
            Action::NotePrev => "note_prev",
            Action::NoteNext => "note_next",
            Action::ToNoteList => "to_note_list",
            Action::ToNoteEditor => "to_note_editor",
            Action::OpenNote => "open_note",
            Action::RenameNote => "rename_note",
            Action::DeleteNote => "delete_note",
            Action::AddTodo => "add_todo",
            Action::ToggleTodo => "toggle_todo",
            Action::DeleteTodo => "delete_todo",
            Action::COUNT => "",
        }
    }

    fn from_id(s: &str) -> Option<Action> {
        Some(match s {
            "show_hide" => Action::ShowHide,
            "hide" => Action::Hide,
            "new_note" => Action::NewNote,
            "note_prev" => Action::NotePrev,
            "note_next" => Action::NoteNext,
            "to_note_list" => Action::ToNoteList,
            "to_note_editor" => Action::ToNoteEditor,
            "open_note" => Action::OpenNote,
            "rename_note" => Action::RenameNote,
            "delete_note" => Action::DeleteNote,
            "add_todo" => Action::AddTodo,
            "toggle_todo" => Action::ToggleTodo,
            "delete_todo" => Action::DeleteTodo,
            _ => return None,
        })
    }
}

pub struct Entry {
    pub action: Action,
    pub label: &'static str,
    pub scope: Scope,
    /// 固定项：界面上只展示，不允许修改
    pub fixed: bool,
    pub default: Binding,
}

/// 全部操作，按设置页上的显示顺序排列。第一行是全局热键，其余按位置分组
pub static ENTRIES: [Entry; Action::COUNT as usize] = [
    Entry { action: Action::ShowHide, label: "唤起 / 隐藏窗口", scope: Scope::System, fixed: false, default: Binding::new(MOD_CONTROL | MOD_ALT, VK_N) },
    Entry { action: Action::Hide, label: "隐藏窗口", scope: Scope::Global, fixed: true, default: Binding::new(0, VK_ESCAPE) },
    Entry { action: Action::NewNote, label: "新建笔记", scope: Scope::Global, fixed: false, default: Binding::new(MOD_CONTROL, VK_N) },
    Entry { action: Action::NotePrev, label: "上一条笔记", scope: Scope::Editor, fixed: false, default: Binding::new(MOD_CONTROL, VK_UP) },
    Entry { action: Action::NoteNext, label: "下一条笔记", scope: Scope::Editor, fixed: false, default: Binding::new(MOD_CONTROL, VK_DOWN) },
    Entry { action: Action::ToNoteList, label: "跳到左侧列表", scope: Scope::Editor, fixed: false, default: Binding::new(MOD_SHIFT, VK_TAB) },
    Entry { action: Action::ToNoteEditor, label: "回到编辑器", scope: Scope::NoteList, fixed: false, default: Binding::new(MOD_SHIFT, VK_TAB) },
    Entry { action: Action::OpenNote, label: "打开笔记", scope: Scope::NoteList, fixed: false, default: Binding::new(0, VK_ENTER) },
    Entry { action: Action::RenameNote, label: "重命名", scope: Scope::NoteList, fixed: false, default: Binding::new(0, VK_F2) },
    Entry { action: Action::DeleteNote, label: "删除笔记", scope: Scope::NoteList, fixed: false, default: Binding::new(0, VK_DELETE) },
    Entry { action: Action::AddTodo, label: "添加待办", scope: Scope::TodoInput, fixed: true, default: Binding::new(0, VK_ENTER) },
    Entry { action: Action::ToggleTodo, label: "切换完成", scope: Scope::TodoList, fixed: false, default: Binding::new(0, VK_SPACE) },
    Entry { action: Action::DeleteTodo, label: "删除待办", scope: Scope::TodoList, fixed: false, default: Binding::new(0, VK_DELETE) },
];

pub fn entry(action: Action) -> &'static Entry {
    &ENTRIES[action as usize]
}

/// 每个操作的当前键位（下标 = Action）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyBindings([Binding; Action::COUNT as usize]);

impl Default for KeyBindings {
    fn default() -> Self {
        KeyBindings(std::array::from_fn(|i| ENTRIES[i].default))
    }
}

impl KeyBindings {
    pub fn get(self, action: Action) -> Binding {
        self.0[action as usize]
    }

    /// 全局热键（表的第一行）
    pub fn hotkey(self) -> Binding {
        self.get(Action::ShowHide)
    }

    pub fn set(&mut self, action: Action, b: Binding) {
        self.0[action as usize] = b;
    }

    /// 在 scope 处按下 b 会触发的操作。修饰键精确匹配（Ctrl+Shift+↓ 不算 Ctrl+↓）；
    /// 「通用」的操作在任何位置都生效。没有则 None，按键交还控件。
    /// 全局热键由系统截走、不经过这里，所以永远不会被查到
    pub fn lookup(self, scope: Scope, b: Binding) -> Option<Action> {
        ENTRIES
            .iter()
            .filter(|e| e.scope != Scope::System)
            .find(|e| (e.scope == scope || e.scope == Scope::Global) && self.0[e.action as usize] == b)
            .map(|e| e.action)
    }
}

/// 当前按下的修饰键（与线程消息队列同步的状态，即产生当前这条按键时的状态）。按键分发与
/// 设置页的录入都用它：按的是哪一下键，就看那一下产生时按着哪些修饰键，修饰键松得再快也不受影响
pub fn pressed_mods() -> u32 {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT};
    unsafe {
        let down = |vk: u16| (GetKeyState(vk as i32) as i16) < 0;
        let mut m = 0;
        if down(VK_CONTROL) {
            m |= MOD_CONTROL;
        }
        if down(VK_MENU) {
            m |= MOD_ALT;
        }
        if down(VK_SHIFT) {
            m |= MOD_SHIFT;
        }
        if down(VK_LWIN) || down(VK_RWIN) {
            m |= MOD_WIN;
        }
        m
    }
}

/// 两个位置是否会同时听到同一个键：同一位置，或其中一个是「通用」。全局热键由系统
/// 先截走，与所有位置互斥
fn scopes_overlap(a: Scope, b: Scope) -> bool {
    a == b || a == Scope::Global || b == Scope::Global || a == Scope::System || b == Scope::System
}

fn is_f_key(vk: u32) -> bool {
    (VK_F1..=VK_F12).contains(&vk)
}

/// 能当主键的虚拟键码：键盘消息里会出现的 0x08~0xFE，去掉输入法 / 注入输入用的伪键码
fn is_key(vk: u32) -> bool {
    (0x08..=0xFE).contains(&vk) && !matches!(vk, 0xE5 | 0xE6 | 0xE7)
}

/// 系统自己要用的组合：窗口切换 / 关闭 / 系统菜单 / 任务管理器
fn system_reserved(b: Binding) -> bool {
    // 只看 Ctrl / Alt 的有无，Shift 不改变这些组合的系统含义（Alt+Shift+Tab 仍是切窗口）
    match (b.mods & MOD_CONTROL != 0, b.mods & MOD_ALT != 0) {
        (false, true) => matches!(b.vk, VK_F4 | VK_TAB | VK_ESCAPE | VK_SPACE),
        (true, false) => b.vk == VK_ESCAPE,
        _ => false,
    }
}

/// 编辑器控件自带的命令与文本输入：接管了就没法复制粘贴 / 移光标 / 扩选
fn edit_command(b: Binding) -> bool {
    // Ctrl（可带 Shift）：剪贴板/撤销/全选、按词移动、文档首尾、删词、换行、复制；Ctrl+Space 是输入法开关
    if b.mods & MOD_CONTROL != 0 && b.mods & MOD_ALT == 0 {
        return matches!(
            b.vk,
            0x41 | 0x43 | 0x56 | 0x58 | 0x5A | 0x59 // A C V X Z Y
                | VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_BACK | VK_INSERT | VK_ENTER | VK_SPACE
        );
    }
    // 仅 Shift：扩选与剪切/粘贴
    if b.mods == MOD_SHIFT {
        return matches!(
            b.vk,
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_INSERT | VK_DELETE
        );
    }
    false
}

/// 给操作换键前的校验。通过返回 Ok；不通过返回给用户看的一句话原因。
/// `keys` 是当前的全部键位（含全局热键），用来查冲突
pub fn validate(action: Action, b: Binding, keys: KeyBindings) -> Result<(), String> {
    let e = entry(action);
    if e.fixed {
        return Err("这个键是固定的，不能修改".into());
    }
    if e.scope == Scope::System {
        // 全局热键由系统截走，不经过编辑器 / 列表：只要求带修饰键，Win 键也可以用
        if b.mods == 0 {
            return Err("全局热键需包含 Ctrl / Alt / Shift / Win 至少一个修饰键".into());
        }
    } else {
        let global = keys.hotkey();
        if b == global {
            return Err(format!("与全局热键（{}）相同：系统会先截走它，软件收不到", b.text()));
        }
        if b.mods & MOD_WIN != 0 {
            return Err("不支持 Win 键".into());
        }
    }
    if hotkey::is_modifier(b.vk) {
        return Err("需要一个主键".into());
    }
    if b.vk == VK_PROCESSKEY {
        return Err("输入法正在处理这个按键：切到英文输入状态再按".into());
    }
    if !is_key(b.vk) {
        return Err("这不是可用的按键".into());
    }
    if system_reserved(b) {
        return Err(format!("{} 被系统占用", b.text()));
    }
    // 冲突检查放在位置规则之前：「Esc 已用于隐藏窗口」比「编辑器里需带 Ctrl/Alt」更说到点子上
    for o in ENTRIES.iter() {
        if o.action != action && scopes_overlap(e.scope, o.scope) && keys.get(o.action) == b {
            // 给全局热键换键时点明后果：撞上的那个应用内快捷键会失效
            let why = if e.scope == Scope::System { "：系统会先截走它，软件收不到" } else { "" };
            return Err(format!("{} 已用于「{}」{}", b.text(), o.label, why));
        }
    }
    match e.scope {
        Scope::System => {} // 修饰键的要求已在前面查过
        // 「通用」的操作在编辑器里也会触发，所以按编辑器的规则约束
        Scope::Editor | Scope::Global => {
            let ctrl_or_alt = b.mods & (MOD_CONTROL | MOD_ALT) != 0;
            // 例外：Shift 搭配 Tab / F 键不产生文字，默认的 Shift+Tab 就在这一档
            let shift_nontext = b.mods == MOD_SHIFT && (b.vk == VK_TAB || is_f_key(b.vk));
            if !ctrl_or_alt && !shift_nontext {
                // 「通用」的操作不只用在编辑器里，原因要点明约束来自编辑器
                let reason = match e.scope {
                    Scope::Global => {
                        "「通用」的快捷键在编辑器里同样生效：需包含 Ctrl 或 Alt（Shift 只能搭配 Tab / F 键），否则会影响输入"
                    }
                    _ => "编辑器里的快捷键需包含 Ctrl 或 Alt（Shift 只能搭配 Tab / F 键），否则会影响输入",
                };
                return Err(reason.into());
            }
            if edit_command(b) {
                return Err(format!("{} 是编辑器自带的命令（复制、粘贴、移动光标等）", b.text()));
            }
        }
        Scope::NoteList | Scope::TodoList => {
            let nav = matches!(b.vk, VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_PRIOR | VK_NEXT);
            if b.mods == 0 && nav {
                return Err(format!("列表里的 {} 保留用于移动选择", b.text()));
            }
        }
        Scope::TodoInput => {}
    }
    Ok(())
}

/// 键位是否以 `kb_<id>` 行落盘：固定项是常量；全局热键走 hotkey_mods / hotkey_vk 两行
fn persisted(e: &Entry) -> bool {
    !e.fixed && e.scope != Scope::System
}

/// 解析一行 `kb_<id>` / `<mods>,<vk>`。固定项、全局热键、未知名字、非法数值（含越界的 vk）
/// 一律返回 None（调用方保留默认值）；mods 只保留 Ctrl / Alt / Shift / Win 四位
pub fn parse_line(key: &str, value: &str) -> Option<(Action, Binding)> {
    let action = Action::from_id(key.strip_prefix("kb_")?)?;
    if !persisted(entry(action)) {
        return None;
    }
    let (m, v) = value.trim().split_once(',')?;
    let mods = m.trim().parse::<u32>().ok()? & (MOD_ALT | MOD_CONTROL | MOD_SHIFT | MOD_WIN);
    let vk = v.trim().parse::<u32>().ok()?;
    if hotkey::is_modifier(vk) || !is_key(vk) {
        return None;
    }
    Some((action, Binding::new(mods, vk)))
}

/// 「恢复默认」在默认热键被占用时用的键位：应用内操作全部回到默认，全局热键保持 `hotkey`
/// 不变。某个默认键位恰好与它相同时返回 Err——这是换键时 `validate` 会拒绝的状态，恢复默认
/// 不能绕过去。默认热键能注册时不需要这一步：整套就是 `KeyBindings::default()`
pub fn default_bindings(hotkey: Binding) -> Result<KeyBindings, String> {
    for e in ENTRIES.iter().filter(|e| persisted(e)) {
        if e.default == hotkey {
            return Err(format!(
                "「{}」的默认键位 {} 与全局热键相同：先修改全局热键，再恢复默认",
                e.label,
                hotkey.text()
            ));
        }
    }
    let mut k = KeyBindings::default();
    k.set(Action::ShowHide, hotkey);
    Ok(k)
}

/// 写入 config.ini 的行：只写以 `kb_` 行落盘的操作（固定项是常量，全局热键另有两行）
pub fn config_lines(keys: KeyBindings) -> String {
    let mut s = String::new();
    for e in ENTRIES.iter().filter(|e| persisted(e)) {
        let b = keys.get(e.action);
        s.push_str(&format!("kb_{}={},{}\n", e.action.id(), b.mods, b.vk));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: u32 = MOD_CONTROL;
    const A: u32 = MOD_ALT;
    const S: u32 = MOD_SHIFT;

    fn kb(mods: u32, vk: u32) -> Binding {
        Binding::new(mods, vk)
    }

    fn check(a: Action, b: Binding) -> Result<(), String> {
        // 默认键位，全局热键即默认的 Ctrl+Alt+N
        validate(a, b, KeyBindings::default())
    }

    fn rejected(a: Action, b: Binding) -> String {
        check(a, b).expect_err(&format!("{} <- {} should be rejected", entry(a).label, b.text()))
    }

    #[test]
    fn defaults_are_the_shipped_keys() {
        let t = |a: Action| KeyBindings::default().get(a).text();
        assert_eq!(t(Action::ShowHide), "Ctrl + Alt + N");
        assert_eq!(KeyBindings::default().hotkey().text(), "Ctrl + Alt + N");
        assert_eq!(t(Action::Hide), "Esc");
        assert_eq!(t(Action::NewNote), "Ctrl + N");
        assert_eq!(t(Action::NotePrev), "Ctrl + Up");
        assert_eq!(t(Action::NoteNext), "Ctrl + Down");
        assert_eq!(t(Action::ToNoteList), "Shift + Tab");
        assert_eq!(t(Action::ToNoteEditor), "Shift + Tab");
        assert_eq!(t(Action::OpenNote), "Enter");
        assert_eq!(t(Action::RenameNote), "F2");
        assert_eq!(t(Action::DeleteNote), "Delete");
        assert_eq!(t(Action::AddTodo), "Enter");
        assert_eq!(t(Action::ToggleTodo), "Space");
        assert_eq!(t(Action::DeleteTodo), "Delete");
    }

    #[test]
    fn lookup_is_scoped_and_global_actions_fire_everywhere() {
        let k = KeyBindings::default();
        for scope in [Scope::Editor, Scope::NoteList, Scope::TodoInput, Scope::TodoList] {
            assert_eq!(k.lookup(scope, kb(0, VK_ESCAPE)), Some(Action::Hide), "{scope:?}");
            assert_eq!(k.lookup(scope, kb(C, VK_N)), Some(Action::NewNote), "{scope:?}");
        }
        assert_eq!(k.lookup(Scope::Editor, kb(C, VK_DOWN)), Some(Action::NoteNext));
        assert_eq!(k.lookup(Scope::NoteList, kb(C, VK_DOWN)), None);
        assert_eq!(k.lookup(Scope::NoteList, kb(0, VK_F2)), Some(Action::RenameNote));
        assert_eq!(k.lookup(Scope::Editor, kb(0, VK_F2)), None);
        // 同一个 Delete / Enter 在不同位置各管各的
        assert_eq!(k.lookup(Scope::NoteList, kb(0, VK_DELETE)), Some(Action::DeleteNote));
        assert_eq!(k.lookup(Scope::TodoList, kb(0, VK_DELETE)), Some(Action::DeleteTodo));
        assert_eq!(k.lookup(Scope::TodoInput, kb(0, VK_ENTER)), Some(Action::AddTodo));
        assert_eq!(k.lookup(Scope::NoteList, kb(0, VK_ENTER)), Some(Action::OpenNote));
        // 全局热键由系统截走，任何位置都查不到它
        for scope in [Scope::System, Scope::Global, Scope::Editor, Scope::NoteList, Scope::TodoInput, Scope::TodoList] {
            assert_eq!(k.lookup(scope, kb(A | C, VK_N)), None, "{scope:?}");
        }
    }

    #[test]
    fn lookup_matches_modifiers_exactly() {
        let k = KeyBindings::default();
        // Ctrl+Shift+↓ 不是 Ctrl+↓
        assert_eq!(k.lookup(Scope::Editor, kb(C | S, VK_DOWN)), None);
        assert_eq!(k.lookup(Scope::Editor, kb(C | A, VK_DOWN)), None);
        // Shift+Tab 精确；单 Tab 仍归编辑器输入制表符
        assert_eq!(k.lookup(Scope::Editor, kb(S, VK_TAB)), Some(Action::ToNoteList));
        assert_eq!(k.lookup(Scope::Editor, kb(0, VK_TAB)), None);
        assert_eq!(k.lookup(Scope::Editor, kb(C, VK_TAB)), None);
    }

    #[test]
    fn rebinding_takes_effect_through_lookup() {
        let mut k = KeyBindings::default();
        k.set(Action::NoteNext, kb(C, VK_NEXT));
        assert_eq!(k.lookup(Scope::Editor, kb(C, VK_NEXT)), Some(Action::NoteNext));
        assert_eq!(k.lookup(Scope::Editor, kb(C, VK_DOWN)), None);
    }

    #[test]
    fn fixed_actions_cannot_be_rebound() {
        assert!(entry(Action::Hide).fixed && entry(Action::AddTodo).fixed);
        assert_eq!(rejected(Action::Hide, kb(C, VK_N)), "这个键是固定的，不能修改");
    }

    #[test]
    fn rejects_global_hotkey_win_modifier_only_and_system_combos() {
        assert!(rejected(Action::NoteNext, kb(A | C, VK_N)).contains("全局热键"));
        assert!(rejected(Action::NoteNext, kb(MOD_WIN | C, VK_N)).contains("Win"));
        assert!(rejected(Action::NoteNext, kb(C, 0x11)).contains("主键"));
        assert!(rejected(Action::NoteNext, kb(A, VK_F4)).contains("系统占用"));
        assert!(rejected(Action::NoteNext, kb(A, VK_TAB)).contains("系统占用"));
        assert!(rejected(Action::NoteNext, kb(A | S, VK_TAB)).contains("系统占用"));
        assert!(rejected(Action::NoteNext, kb(C, VK_ESCAPE)).contains("系统占用"));
        // Ctrl+F4 不是系统组合
        assert!(check(Action::NoteNext, kb(C, VK_F4)).is_ok());
    }

    #[test]
    fn editor_scope_requires_ctrl_or_alt() {
        for good in [kb(C, VK_NEXT), kb(A, 0x4A), kb(C | S, 0x50), kb(S, VK_F2)] {
            assert_eq!(check(Action::NoteNext, good), Ok(()), "{}", good.text());
        }
        // Shift+Tab 本身就是「跳到左侧列表」的默认键
        assert_eq!(check(Action::ToNoteList, kb(S, VK_TAB)), Ok(()));
        // 裸键、Shift+字母、Shift+方向键（扩选）/Shift+Home（扩选）都会影响输入
        for bad in [kb(0, 0x74), kb(S, 0x41), kb(S, VK_DOWN), kb(S, VK_HOME)] {
            let why = rejected(Action::NoteNext, bad);
            assert!(why.contains("编辑器里的快捷键") && why.contains("Ctrl 或 Alt"), "{}: {why}", bad.text());
        }
        // 「通用」的操作在编辑器里也触发，同样受约束；原因要点明这一点
        let why = rejected(Action::NewNote, kb(0, VK_N));
        assert!(why.contains("通用") && why.contains("编辑器") && why.contains("Ctrl 或 Alt"), "{why}");
        assert!(check(Action::NewNote, kb(A | C, 0x50)).is_ok());
    }

    #[test]
    fn editor_scope_keeps_edit_commands() {
        for (m, v) in [
            (C, 0x56),     // Ctrl+V
            (C, 0x43),     // Ctrl+C
            (C, 0x5A),     // Ctrl+Z
            (C | S, VK_LEFT),
            (C, VK_HOME),
            (C, VK_BACK),
            (C, VK_ENTER),
            (C, VK_SPACE),
        ] {
            assert!(rejected(Action::NotePrev, kb(m, v)).contains("编辑器自带的命令"), "{m:#x},{v:#x}");
        }
        // Alt 组合不撞编辑命令
        assert!(check(Action::NotePrev, kb(A, 0x56)).is_ok());
    }

    #[test]
    fn list_scope_keeps_navigation_but_allows_bare_keys() {
        assert!(check(Action::RenameNote, kb(0, VK_F4)).is_ok());
        assert!(check(Action::RenameNote, kb(C, VK_UP)).is_ok());
        assert!(check(Action::ToggleTodo, kb(0, 0x50)).is_ok());
        for v in [VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_HOME, VK_END, VK_PRIOR, VK_NEXT] {
            assert!(rejected(Action::RenameNote, kb(0, v)).contains("移动选择"), "{v:#x}");
        }
    }

    #[test]
    fn rejects_conflicts_in_the_same_or_overlapping_scope() {
        // 编辑器里 Ctrl+↑ 已被「上一条笔记」占用
        assert!(rejected(Action::ToNoteList, kb(C, VK_UP)).contains("上一条笔记"));
        // 通用操作与所有位置互斥
        assert!(rejected(Action::NoteNext, kb(0, VK_ESCAPE)).contains("隐藏窗口"));
        assert!(rejected(Action::RenameNote, kb(C, VK_N)).contains("新建笔记"));
        assert!(rejected(Action::NewNote, kb(S, VK_TAB)).contains("跳到左侧列表"));
        // 同一列表里重复
        assert!(rejected(Action::RenameNote, kb(0, VK_DELETE)).contains("删除笔记"));
        assert!(rejected(Action::ToggleTodo, kb(0, VK_DELETE)).contains("删除待办"));
    }

    #[test]
    fn same_key_in_different_scopes_is_allowed() {
        // 待办列表里没有 F2：把「切换完成」设成 F2 可以
        assert!(check(Action::ToggleTodo, kb(0, VK_F2)).is_ok());
        // 笔记列表里没有 Space：把「重命名」设成 Space 可以
        assert!(check(Action::RenameNote, kb(0, VK_SPACE)).is_ok());
    }

    #[test]
    fn global_hotkey_needs_a_modifier_and_may_use_win() {
        assert!(check(Action::ShowHide, kb(MOD_WIN | C, 0x4B)).is_ok());
        assert!(check(Action::ShowHide, kb(S, 0x51)).is_ok());
        // 录成当前的值也算通过
        assert!(check(Action::ShowHide, kb(A | C, VK_N)).is_ok());
        assert_eq!(rejected(Action::ShowHide, kb(0, 0x4B)), "全局热键需包含 Ctrl / Alt / Shift / Win 至少一个修饰键");
        assert!(rejected(Action::ShowHide, kb(C, 0x11)).contains("主键"));
        assert!(rejected(Action::ShowHide, kb(A, VK_PROCESSKEY)).contains("输入法"));
        // 注册成全局热键会让别的窗口也关不掉 / 切不了，事先拦住
        for b in [kb(A, VK_F4), kb(A, VK_TAB), kb(A | S, VK_TAB), kb(C, VK_ESCAPE)] {
            assert!(rejected(Action::ShowHide, b).contains("系统占用"), "{}", b.text());
        }
    }

    #[test]
    fn global_hotkey_cannot_take_an_in_app_shortcut() {
        // 应用内快捷键被系统截走就失效了，任何位置的都不行
        let why = rejected(Action::ShowHide, kb(C, VK_N));
        assert!(why.contains("新建笔记") && why.contains("系统会先截走"), "{why}");
        assert!(rejected(Action::ShowHide, kb(C, VK_UP)).contains("上一条笔记"));
        assert!(check(Action::ShowHide, kb(A | C, VK_N)).is_ok());
        // 反过来跟着热键走：改掉热键后，旧组合键就可以分给应用内操作，新组合键不行
        let mut k = KeyBindings::default();
        k.set(Action::ShowHide, kb(A, 0x51));
        assert!(validate(Action::NoteNext, kb(A | C, VK_N), k).is_ok());
        assert!(validate(Action::NoteNext, kb(A, 0x51), k).unwrap_err().contains("全局热键"));
    }

    #[test]
    fn config_lines_round_trip() {
        let mut k = KeyBindings::default();
        k.set(Action::NoteNext, kb(C, VK_NEXT));
        let text = config_lines(k);
        assert!(text.contains("kb_note_next=2,34\n"), "{text}");
        assert!(text.contains("kb_new_note=2,78\n"), "{text}");
        // 固定项与全局热键不写盘（热键走 hotkey_mods / hotkey_vk）
        assert!(!text.contains("kb_hide=") && !text.contains("kb_add_todo=") && !text.contains("kb_show_hide="), "{text}");
        let mut back = KeyBindings::default();
        for line in text.lines() {
            let (key, value) = line.split_once('=').unwrap();
            let (a, binding) = parse_line(key, value).unwrap();
            back.set(a, binding);
        }
        assert_eq!(back, k);
    }

    #[test]
    fn bad_config_lines_fall_back_to_defaults() {
        for (k, v) in [
            ("kb_note_next", "2"),      // 缺 vk
            ("kb_note_next", "a,34"),   // mods 非数字
            ("kb_note_next", "2,b"),    // vk 非数字
            ("kb_nope", "2,34"),        // 未知名字
            ("kb_hide", "2,34"),        // 固定项
            ("kb_add_todo", "2,34"),    // 固定项
            ("kb_show_hide", "2,78"),   // 全局热键不读 kb_ 行
            ("note_next", "2,34"),      // 缺前缀
            ("kb_note_next", "2,17"),   // 修饰键当主键（0x11 = VK_CONTROL）
            ("kb_note_next", "2,0"),    // vk 越界
            ("kb_note_next", "2,7"),
            ("kb_note_next", "2,255"),
            ("kb_note_next", "2,999"),
            ("kb_note_next", "2,229"), // VK_PROCESSKEY
        ] {
            assert!(parse_line(k, v).is_none(), "{k}={v}");
        }
        // 多余的修饰位被掩掉（16386 = MOD_NOREPEAT|MOD_CONTROL），首尾空白容忍
        let (a, binding) = parse_line("kb_note_next", " 16386 , 34 ").unwrap();
        assert_eq!((a, binding), (Action::NoteNext, kb(C, VK_NEXT)));
        assert_eq!(KeyBindings::default().get(Action::NoteNext), kb(C, VK_DOWN));
    }

    #[test]
    fn rejects_pseudo_and_out_of_range_keys() {
        // 输入法处理掉的按键（vk = VK_PROCESSKEY）不是用户按的键
        assert!(rejected(Action::ToggleTodo, kb(0, VK_PROCESSKEY)).contains("输入法"));
        // 待办列表里裸键本来允许，越界的 vk 仍然拒绝
        for v in [0, 7, 255, 999, 0xE7] {
            assert!(rejected(Action::ToggleTodo, kb(0, v)).contains("可用的按键"), "{v:#x}");
        }
        assert!(check(Action::ToggleTodo, kb(0, 0x08)).is_ok());
        assert!(check(Action::ToggleTodo, kb(0, 0xFE)).is_ok());
    }

    #[test]
    fn reset_fallback_keeps_the_hotkey_and_refuses_defaults_that_clash_with_it() {
        // 默认热键被占用、只能保持现值时：应用内键位回到默认，热键不动
        let k = default_bindings(kb(A | C, VK_N)).unwrap();
        assert_eq!(k.hotkey(), kb(A | C, VK_N));
        assert_eq!(k.get(Action::NoteNext), kb(C, VK_DOWN));
        // 现热键是 Ctrl+N 时撞上「新建笔记」的默认键位：整套不动，说明是哪个操作
        let err = default_bindings(kb(C, VK_N)).expect_err("Ctrl+N is NewNote's default");
        assert!(err.contains("新建笔记") && err.contains("全局热键"), "{err}");
        // 传进来的就是默认热键时，整套即默认
        assert_eq!(default_bindings(kb(A | C, VK_N)), Ok(KeyBindings::default()));
    }
}
