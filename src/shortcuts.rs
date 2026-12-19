use super::*;
use desktop::{small, strong};
use serde::{Deserialize, Serialize};

const ACTIONS: [&str; 4] = ["播放 / 暂停", "上一首", "下一首", "搜索音乐"];
const SCOPE: &str = "Desktop && !TextInput";

#[derive(Serialize, Deserialize)]
#[serde(transparent)]
pub struct Bindings([Option<String>; 4]);

impl Default for Bindings {
    fn default() -> Self {
        Self(
            [
                "space",
                "alt-left",
                "alt-right",
                if cfg!(windows) { "ctrl-f" } else { "cmd-f" },
            ]
            .map(|key| Some(key.into())),
        )
    }
}

fn usable(key: &Keystroke) -> bool {
    let (name, mods) = (key.key.as_str(), key.modifiers);
    if name == "space" {
        return !mods.function && (!mods.platform || !mods.control);
    }
    if mods.function || !(mods.platform || mods.alt || mods.control) {
        return false;
    }
    let letter = name.len() == 1 && name.as_bytes()[0].is_ascii_alphanumeric();
    if !letter && !matches!(name, "left" | "right") {
        return false;
    }
    if mods.platform
        && !mods.alt
        && !mods.control
        && matches!(
            name,
            "a" | "c" | "v" | "x" | "q" | "w" | "m" | "h" | "z" | "l" | "tab"
        )
    {
        return false;
    }
    true
}

impl Bindings {
    fn set(&mut self, index: usize, key: &Keystroke) -> Result<(), String> {
        if !usable(key) {
            return Err("请用组合键（⌘、Control 或 Option）或空格；系统与编辑快捷键保留。".into());
        }
        let new = key.unparse();
        if let Some((i, _)) = self
            .0
            .iter()
            .enumerate()
            .find(|(i, binding)| *i != index && binding.as_ref() == Some(&new))
        {
            return Err(format!("已分配给「{}」", ACTIONS[i]));
        }
        self.0[index] = Some(new);
        Ok(())
    }

    pub fn validate(&mut self) {
        let mut seen = HashSet::new();
        let valid = self.0.iter().flatten().all(|binding| {
            binding.len() < 32
                && Keystroke::parse(binding)
                    .is_ok_and(|key| usable(&key) && key.unparse() == *binding)
                && seen.insert(binding)
        });
        if !valid {
            *self = Self::default();
        }
    }

    pub fn install(&self, cx: &mut App) {
        cx.clear_key_bindings();
        input::bind_keys(cx);
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("escape", Escape, None),
            KeyBinding::new("enter", Submit, Some("TextInput")),
            KeyBinding::new("up", MenuUp, Some(SCOPE)),
            KeyBinding::new("down", MenuDown, Some(SCOPE)),
            KeyBinding::new("enter", MenuEnter, Some(SCOPE)),
        ]);
        #[cfg(target_os = "macos")]
        cx.bind_keys([KeyBinding::new(
            "cmd-shift-l",
            ToggleFloatingLyrics,
            Some("Desktop"),
        )]);
        for (index, key) in self.0.iter().enumerate() {
            let Some(key) = key else { continue };
            let context = Some(SCOPE);
            cx.bind_keys([match index {
                0 => KeyBinding::new(key, MediaToggle, context),
                1 => KeyBinding::new(key, PrevTrack, context),
                2 => KeyBinding::new(key, NextTrack, context),
                _ => KeyBinding::new(key, Find, context),
            }]);
        }
    }
}

impl Music {
    pub(super) fn record_shortcut(&mut self, key: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(index) = self.shortcut_recording else {
            return false;
        };
        if key.key == "escape" {
            self.shortcut_recording = None;
            self.shortcut_feedback = "已取消录入".into();
        } else {
            match self.library.shortcuts.set(index, key) {
                Ok(()) => {
                    self.shortcut_recording = None;
                    self.shortcut_feedback = format!("已更新「{}」", ACTIONS[index]);
                    self.library.shortcuts.install(cx);
                    self.save();
                }
                Err(e) => self.shortcut_feedback = e,
            }
        }
        cx.notify();
        true
    }

    pub(super) fn shortcut_settings(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        col()
            .gap_2()
            .child(small(
                "点按按键后录入新组合，按 Esc 取消；输入文字时不触发。",
                p.muted,
            ))
            .children(ACTIONS.iter().copied().enumerate().map(|(index, label)| {
                row()
                    .min_h(px(40.))
                    .gap_2()
                    .child(small(label, p.muted).flex_1())
                    .child(
                        button(
                            ("shortcut-record", index),
                            if self.shortcut_recording == Some(index) {
                                "请按快捷键…".into()
                            } else {
                                self.library.shortcuts.0[index]
                                    .clone()
                                    .unwrap_or_else(|| "未设置".into())
                            },
                        )
                        .bg(rgb(p.raised))
                        .on_click(cx.listener(move |m, _, w, cx| {
                            m.shortcut_feedback.clear();
                            m.shortcut_recording =
                                (m.shortcut_recording != Some(index)).then_some(index);
                            w.focus(&m.focus);
                            cx.notify();
                        })),
                    )
                    .when(self.library.shortcuts.0[index].is_some(), |d| {
                        d.child(
                            button(("shortcut-clear", index), "清除").on_click(cx.listener(
                                move |m, _, _, cx| {
                                    m.library.shortcuts.0[index] = None;
                                    m.library.shortcuts.install(cx);
                                    m.shortcut_recording = None;
                                    m.shortcut_feedback = "已清除".into();
                                    m.save();
                                    cx.notify();
                                },
                            )),
                        )
                    })
            }))
            .when(!self.shortcut_feedback.is_empty(), |d| {
                d.child(small(self.shortcut_feedback.clone(), p.cyan))
            })
            .child(
                button("reset-shortcuts", "恢复默认")
                    .bg(rgb(p.raised))
                    .on_click(cx.listener(|m, _, _, cx| {
                        m.library.shortcuts = Default::default();
                        m.library.shortcuts.install(cx);
                        m.shortcut_recording = None;
                        m.shortcut_feedback = "已恢复默认快捷键".into();
                        m.save();
                        cx.notify();
                    })),
            )
            .child(strong("返回 · Esc").text_size(px(10.)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Bindings, Keystroke};

    #[test]
    fn only_valid_nonconflicting_bindings_replace_defaults() {
        let mut keys = Bindings::default();
        for name in [
            "cmd-q",
            "cmd-c",
            "cmd-shift-l",
            "escape",
            "x",
            "alt-left",
            "enter",
        ] {
            assert!(
                keys.set(0, &Keystroke::parse(name).unwrap()).is_err(),
                "{name}"
            );
        }
        keys.set(0, &Keystroke::parse("ctrl-alt-j").unwrap())
            .unwrap();
        keys.0[1] = None;
        let mut saved: Bindings =
            serde_json::from_slice(&serde_json::to_vec(&keys).unwrap()).unwrap();
        saved.validate();
        assert_eq!(saved.0[0].as_deref(), Some("ctrl-alt-j"));
        assert_eq!(saved.0[1], None);
        saved.0[1] = Some("cmd-q".into());
        saved.validate();
        assert_eq!(saved.0, Bindings::default().0);
    }
}
