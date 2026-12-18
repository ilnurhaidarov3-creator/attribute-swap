use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use mod_api::prelude::*;
use mod_api::{
    ClientHost, Flow, Hooks, InputKeyEvent, KeyAction, KeyMappingPreEvent, NativeMod,
};

/// Глобальный переключатель состояния бинда (Вкл / Выкл)
static SWAP_ENABLED: AtomicBool = AtomicBool::new(false);

/// Настройки мода (автоматически создаются в config/attr_swap.toml)
struct Config {
    toggle_key: String,     // Клавиша переключения режима (по умолчанию "key.keyboard.r")
    trigger_mapping: String, // "key.attack" (ЛКМ) или "key.use" (ПКМ)
    target_slot: u8,         // Целевой слот хотбара (1..=9), по умолчанию 6
    source_slot: u8,         // Слот-источник (1..=9), 0 = срабатывать с любого слота
}

impl Default for Config {
    fn default() -> Self {
        Self {
            toggle_key: "key.keyboard.r".to_string(),
            trigger_mapping: "key.attack".to_string(),
            target_slot: 6,
            source_slot: 0, // 0 означает работу с любого активного слота
        }
    }
}

fn config_path() -> PathBuf {
    // Ищем папку config рядом с директорией запуска игры
    PathBuf::from("config").join("attr_swap.toml")
}

fn load_config() -> Config {
    let path = config_path();
    if let Ok(content) = fs::read_to_string(&path) {
        let mut cfg = Config::default();
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim();
                let val = v.trim().trim_matches('"').trim_matches('\'');
                match key {
                    "toggle_key" => cfg.toggle_key = val.to_string(),
                    "trigger_button" => {
                        cfg.trigger_mapping = match val.to_lowercase().as_str() {
                            "right" | "rmb" | "key.use" => "key.use".to_string(),
                            _ => "key.attack".to_string(),
                        };
                    }
                    "target_slot" => {
                        if let Ok(n) = val.parse::<u8>() {
                            if (1..=9).contains(&n) {
                                cfg.target_slot = n;
                            }
                        }
                    }
                    "source_slot" => {
                        if let Ok(n) = val.parse::<u8>() {
                            if (0..=9).contains(&n) {
                                cfg.source_slot = n;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        return cfg;
    }

    // Если файла еще нет — создаем дефолтный config/attr_swap.toml
    let default_text = "\
# Клавиша для включения/выключения бинда (ванильное имя, например: key.keyboard.r, key.keyboard.f6, key.keyboard.v)
toggle_key = \"key.keyboard.r\"

# Кнопка-триггер: \"left\" (ЛКМ / key.attack) или \"right\" (ПКМ / key.use)
trigger_button = \"left\"

# На какой слот переключаться в тот же тик при клике (1..9)
target_slot = 6

# С какого слота срабатывать (1..9). Укажите 0, чтобы срабатывало с любого слота
source_slot = 0
";
    let _ = fs::create_dir_all("config");
    let _ = fs::write(&path, default_text);
    Config::default()
}

pub struct AttrSwapMod;

impl NativeMod for AttrSwapMod {
    fn new() -> Self {
        let _ = load_config();
        Self
    }
}

impl Hooks for AttrSwapMod {
    /// Переключение режима по горячей клавише (как смена бинда в настройках)
    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action != KeyAction::Press {
            return;
        }
        // Не переключаем, если открыт чат, инвентарь или меню
        if !host.playing() {
            return;
        }

        let cfg = load_config();
        if event.key == cfg.toggle_key {
            let prev = SWAP_ENABLED.load(Ordering::Relaxed);
            let next = !prev;
            SWAP_ENABLED.store(next, Ordering::Relaxed);
        }
    }

    /// Срабатывание при нажатии ЛКМ / ПКМ: в тот же тик нажимается целевой слот
    fn key_mapping_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut KeyMappingPreEvent<'_>,
    ) -> Flow {
        if !event.pressed || !SWAP_ENABLED.load(Ordering::Relaxed) {
            return Flow::Continue;
        }

        let cfg = load_config();
        if event.mapping == cfg.trigger_mapping {
            // Если задан конкретный source_slot (1..9), проверяем текущий слот игрока
            let slot_ok = if cfg.source_slot == 0 {
                true
            } else if let Some(player) = host.local_player() {
                player.selected_slot(host) == (cfg.source_slot - 1)
            } else {
                true
            };

            if slot_ok {
                let target_mapping = format!("key.hotbar.{}", cfg.target_slot);
                let _ = host.click_mapping(&target_mapping);
            }
        }

        Flow::Continue
    }
}

mod_api::export_native_mod!(AttrSwapMod);
