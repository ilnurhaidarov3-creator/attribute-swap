use std::sync::atomic::{AtomicBool, Ordering};
use mod_api::{
    ClientHost, Flow, Hooks, InputKeyEvent, KeyAction, KeyMappingPreEvent, Registrar,
    RegistrationContext, SettingSpec, Text,
};

static SWAP_ENABLED: AtomicBool = AtomicBool::new(false);

const TOGGLE_KEYS: &[(&str, &str)] = &[
    ("key.keyboard.r", "R"),
    ("key.keyboard.f6", "F6"),
    ("key.keyboard.f7", "F7"),
    ("key.keyboard.v", "V"),
    ("key.keyboard.g", "G"),
    ("key.keyboard.x", "X"),
    ("key.keyboard.z", "Z"),
    ("key.keyboard.c", "C"),
    ("key.keyboard.tab", "Tab"),
];

#[derive(Default)]
pub struct AttributeSwapMod;

#[mod_api::horizon_mod]
impl Hooks for AttributeSwapMod {
    /// Регистрация виджетов настроек в меню Options -> Mods -> Attribute Swap -> Config
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let _ = r.register_setting(SettingSpec::choice(
            "trigger_button",
            "attribute_swap.setting.trigger_button",
            [
                "attribute_swap.option.left",
                "attribute_swap.option.right",
            ],
            0,
        ));

        let _ = r.register_setting(SettingSpec::range(
            "target_slot",
            "attribute_swap.setting.target_slot",
            1.0,
            9.0,
            1.0,
            6.0,
        ));

        let _ = r.register_setting(SettingSpec::range(
            "source_slot",
            "attribute_swap.setting.source_slot",
            0.0,
            9.0,
            1.0,
            0.0,
        ));

        let key_labels: Vec<String> = (0..TOGGLE_KEYS.len())
            .map(|i| format!("attribute_swap.key.{i}"))
            .collect();

        let _ = r.register_setting(SettingSpec::choice(
            "toggle_key",
            "attribute_swap.setting.toggle_key",
            key_labels,
            0, // По умолчанию R
        ));
    }

    /// Регистрация читаемых названий для всех пунктов настроек
    fn client_setup(&self, host: &mut dyn ClientHost) {
        let mut entries = vec![
            (
                "attribute_swap.setting.trigger_button".to_string(),
                "Trigger Button".to_string(),
            ),
            (
                "attribute_swap.option.left".to_string(),
                "Left Click (Attack)".to_string(),
            ),
            (
                "attribute_swap.option.right".to_string(),
                "Right Click (Use)".to_string(),
            ),
            (
                "attribute_swap.setting.target_slot".to_string(),
                "Target Slot (1-9)".to_string(),
            ),
            (
                "attribute_swap.setting.source_slot".to_string(),
                "Source Slot (0 = Any)".to_string(),
            ),
            (
                "attribute_swap.setting.toggle_key".to_string(),
                "Toggle Key".to_string(),
            ),
        ];

        for (i, (_, label)) in TOGGLE_KEYS.iter().enumerate() {
            entries.push((format!("attribute_swap.key.{i}"), (*label).to_string()));
        }

        let _ = host.set_translations("en_us", &entries);
    }

    /// Переключение режима по выбранной клавише + вывод статуса над хотбаром
    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action != KeyAction::Press || !host.playing() {
            return;
        }

        let key_idx = host.setting_choice("toggle_key").unwrap_or(0) as usize;
        let (expected_key, _) = TOGGLE_KEYS.get(key_idx).copied().unwrap_or(TOGGLE_KEYS[0]);

        if event.key == expected_key {
            let next = !SWAP_ENABLED.load(Ordering::Relaxed);
            SWAP_ENABLED.store(next, Ordering::Relaxed);

            let status_text = if next {
                "§aAttribute Swap: ON"
            } else {
                "§cAttribute Swap: OFF"
            };
            let _ = host.show_action_bar(Text::literal(status_text));
        }
    }

    /// Срабатывание свапа слота в тот же тик при нажатии ЛКМ или ПКМ
    fn key_mapping_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut KeyMappingPreEvent<'_>,
    ) -> Flow {
        if !event.pressed || !SWAP_ENABLED.load(Ordering::Relaxed) {
            return Flow::Continue;
        }

        let trigger_idx = host.setting_choice("trigger_button").unwrap_or(0);
        let expected_mapping = if trigger_idx == 1 {
            "key.use"
        } else {
            "key.attack"
        };

        if event.mapping == expected_mapping {
            let source_slot = host.setting_f64("source_slot").unwrap_or(0.0).round() as u8;
            let slot_ok = if source_slot == 0 {
                true
            } else if let Some(player) = host.local_player() {
                player.selected_slot(host) == Some((source_slot - 1) as usize)
            } else {
                true
            };

            if slot_ok {
                let target_slot = (host.setting_f64("target_slot").unwrap_or(6.0).round() as u8)
                    .clamp(1, 9);
                let target_mapping = format!("key.hotbar.{}", target_slot);
                let _ = host.click_mapping(&target_mapping);
            }
        }

        Flow::Continue
    }
}
