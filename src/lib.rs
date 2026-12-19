use mod_api::{
    ClientHost, ClientTickPostEvent, Flow, Hooks, InputKeyEvent, KeyAction, KeyMappingPreEvent,
    KeyRegistration, Registrar, RegistrationContext, SettingSpec, Text,
};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

static SWAP_ENABLED: AtomicBool = AtomicBool::new(false);
static SYNTHETIC_CLICK: AtomicBool = AtomicBool::new(false);
static TOGGLED_THIS_TICK: AtomicBool = AtomicBool::new(false);

// Этапы комбо:
// 0 = ожидание клика игрока
// 1 = удар топором прошёл -> переключаем на булаву и бьём булавой
// 2 = удар булавой прошёл -> возвращаем слот топора (если включён auto_return)
static COMBO_STAGE: AtomicU8 = AtomicU8::new(0);
static SAVED_SOURCE_SLOT: AtomicU8 = AtomicU8::new(0);

#[derive(Default)]
pub struct AttributeSwapMod;

fn reset_combo() {
    COMBO_STAGE.store(0, Ordering::Relaxed);
    SAVED_SOURCE_SLOT.store(0, Ordering::Relaxed);
    SYNTHETIC_CLICK.store(false, Ordering::Relaxed);
}

fn toggle_swap_state(host: &mut dyn ClientHost) {
    // Защита от двойного срабатывания (если сработали и key_mapping_pre, и input_key)
    if TOGGLED_THIS_TICK.swap(true, Ordering::Relaxed) {
        return;
    }

    let next = !SWAP_ENABLED.load(Ordering::Relaxed);
    SWAP_ENABLED.store(next, Ordering::Relaxed);
    reset_combo();

    let status_text = if next {
        "[Attribute Swap] Shield Break + Mace: ON"
    } else {
        "[Attribute Swap] Shield Break + Mace: OFF"
    };
    let _ = host.show_action_bar(Text::literal(status_text));
}

#[mod_api::horizon_mod]
impl Hooks for AttributeSwapMod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let _ = r.register_key_mapping(
            KeyRegistration::new("toggle", "key.keyboard.r").label("key.attribute_swap.toggle"),
        );

        let _ = r.register_setting(SettingSpec::choice(
            "trigger_button",
            "attribute_swap.setting.trigger_button",
            ["attribute_swap.option.left", "attribute_swap.option.right"],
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
            true,
        ));
    }

    fn key_mapping_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut KeyMappingPreEvent<'_>,
    ) -> Flow {
        if SYNTHETIC_CLICK.load(Ordering::Relaxed) {
            return Flow::Continue;
        }

        if !event.pressed {
            return Flow::Continue;
        }

        // Ловим любой формат имени нашего кейбинда: "toggle", "key.attribute_swap.toggle", "mod.attribute_swap.toggle"
        if event.mapping == "toggle"
            || event.mapping.ends_with(".toggle")
            || event.mapping.ends_with(":toggle")
        {
            toggle_swap_state(host);
            return Flow::Continue;
        }

        if !SWAP_ENABLED.load(Ordering::Relaxed) || !host.playing() {
            return Flow::Continue;
        }

        if COMBO_STAGE.load(Ordering::Relaxed) != 0 {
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

            if slot_ok
                && (1..=9).contains(&current_slot_1_based)
                && current_slot_1_based != target_slot
            {
                SAVED_SOURCE_SLOT.store(current_slot_1_based, Ordering::Relaxed);
                COMBO_STAGE.store(1, Ordering::Relaxed);
            }
        }

        Flow::Continue
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        // Резервный перехват клавиши R, если кастомный mapping не попал в key_mapping_pre
        if event.action == KeyAction::Press && host.playing() && event.key == "key.keyboard.r" {
            toggle_swap_state(host);
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        TOGGLED_THIS_TICK.store(false, Ordering::Relaxed);

        if !SWAP_ENABLED.load(Ordering::Relaxed) || !host.playing() {
            if COMBO_STAGE.load(Ordering::Relaxed) != 0 {
                reset_combo();
            }
            return;
        }

        let stage = COMBO_STAGE.load(Ordering::Relaxed);
        if stage == 0 {
            return;
        }

        match stage {
            1 => {
                let target_slot =
                    (host.setting_f64("target_slot").unwrap_or(6.0).round() as u8).clamp(1, 9);
                let target_mapping = format!("key.hotbar.{}", target_slot);

                SYNTHETIC_CLICK.store(true, Ordering::Relaxed);
                let _ = host.click_mapping(&target_mapping);
                let _ = host.click_mapping("key.attack");
                SYNTHETIC_CLICK.store(false, Ordering::Relaxed);

                if host.setting_bool("auto_return").unwrap_or(true) {
                    COMBO_STAGE.store(2, Ordering::Relaxed);
                } else {
                    reset_combo();
                }
            }
            2 => {
                let return_slot = SAVED_SOURCE_SLOT.load(Ordering::Relaxed);
                if (1..=9).contains(&return_slot) {
                    let return_mapping = format!("key.hotbar.{}", return_slot);
                    SYNTHETIC_CLICK.store(true, Ordering::Relaxed);
                    let _ = host.click_mapping(&return_mapping);
                    SYNTHETIC_CLICK.store(false, Ordering::Relaxed);
                }
                reset_combo();
            }
            _ => reset_combo(),
        }
    }
}
