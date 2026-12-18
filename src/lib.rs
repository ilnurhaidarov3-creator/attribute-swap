use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use mod_api::{
    ClientHost, Flow, Hooks, InputKeyEvent, KeyAction, KeyMappingPreEvent, Registrar,
    RegistrationContext, SettingSpec, Text,
};

static SWAP_ENABLED: AtomicBool = AtomicBool::new(false);
/// Слот (1..=9), на который нужно вернуться; 0 = возврат не запланирован
static PENDING_RETURN_SLOT: AtomicU8 = AtomicU8::new(0);
/// Счётчик тиков ожидания перед возвратом
static RETURN_DELAY_TICKS: AtomicU8 = AtomicU8::new(0);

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

        let _ = r.register_setting(SettingSpec::toggle(
            "auto_return",
            "attribute_swap.setting.auto_return",
            false,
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

    /// Переключение режима по выбранной клавише + вывод статуса над хотбаром
    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action != KeyAction::Press || !host.playing() {
            return;
        }

        let key_idx = host.setting_choice("toggle_key").unwrap_or(0) as usize;
        let expected_key = TOGGLE_KEYS.get(key_idx).copied().unwrap_or(TOGGLE_KEYS[0]);

        if event.key == expected_key {
            let next = !SWAP_ENABLED.load(Ordering::Relaxed);
            SWAP_ENABLED.store(next, Ordering::Relaxed);
            PENDING_RETURN_SLOT.store(0, Ordering::Relaxed);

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
            let current_slot_1_based = host
                .local_player()
                .and_then(|p| p.selected_slot(host))
                .map(|s| (s as u8) + 1)
                .unwrap_or(0);

            let source_slot = host.setting_f64("source_slot").unwrap_or(0.0).round() as u8;
            let slot_ok = if source_slot == 0 {
                true
            } else {
                current_slot_1_based == source_slot
            };

            let target_slot =
                (host.setting_f64("target_slot").unwrap_or(6.0).round() as u8).clamp(1, 9);

            // Не срабатываем, если мы уже держим целевой слот
            if slot_ok && current_slot_1_based != target_slot {
                let target_mapping = format!("key.hotbar.{}", target_slot);
                let _ = host.click_mapping(&target_mapping);

                // Если включён Auto Return — запоминаем исходный слот и вернёмся на него через 1 тик
                if host.setting_bool("auto_return").unwrap_or(false) && current_slot_1_based != 0 {
                    PENDING_RETURN_SLOT.store(current_slot_1_based, Ordering::Relaxed);
                    RETURN_DELAY_TICKS.store(1, Ordering::Relaxed);
                }
            }
        }

        Flow::Continue
    }

    /// Возврат на исходный слот после завершения тика удара / рывка
    fn client_tick_post(&self, host: &mut dyn ClientHost) {
        let return_slot = PENDING_RETURN_SLOT.load(Ordering::Relaxed);
        if return_slot == 0 {
            return;
        }

        let delay = RETURN_DELAY_TICKS.load(Ordering::Relaxed);
        if delay > 0 {
            RETURN_DELAY_TICKS.store(delay - 1, Ordering::Relaxed);
            return;
        }

        PENDING_RETURN_SLOT.store(0, Ordering::Relaxed);
        let return_mapping = format!("key.hotbar.{}", return_slot);
        let _ = host.click_mapping(&return_mapping);
    }
}
