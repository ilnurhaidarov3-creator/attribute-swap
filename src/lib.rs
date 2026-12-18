use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use mod_api::{
    ClientHost, ClientTickPostEvent, Flow, Hooks, KeyMappingPreEvent,
    KeyRegistration, Registrar, RegistrationContext, SettingSpec, Text,
};

static SWAP_ENABLED: AtomicBool = AtomicBool::new(false);

// Этапы комбо:
// 0 = ожидание
// 1 = удар топором прошёл -> пора сменить слот на булаву
// 2 = слот сменён -> пора нанести удар булавой
// 3 = удар булавой нанесён -> пора вернуть слот (если auto_return)
static COMBO_STAGE: AtomicU8 = AtomicU8::new(0);
static SAVED_SOURCE_SLOT: AtomicU8 = AtomicU8::new(0);

#[derive(Default)]
pub struct AttributeSwapMod;

fn toggle_swap_state(host: &mut dyn ClientHost) {
    let next = !SWAP_ENABLED.load(Ordering::Relaxed);
    SWAP_ENABLED.store(next, Ordering::Relaxed);
    COMBO_STAGE.store(0, Ordering::Relaxed);
    SAVED_SOURCE_SLOT.store(0, Ordering::Relaxed);

    let status_text = if next {
        "§aShield Break + Mace: ON"
    } else {
        "§cShield Break + Mace: OFF"
    };
    let _ = host.show_action_bar(Text::literal(status_text));
}

#[mod_api::horizon_mod]
impl Hooks for AttributeSwapMod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let _ = r.register_key_mapping(
            KeyRegistration::new("toggle", "key.keyboard.r")
                .label("key.attribute_swap.toggle"),
        );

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
            1.0,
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
        if !event.pressed {
            return Flow::Continue;
        }

        if event.mapping.contains("attribute_swap") && event.mapping.ends_with("toggle") {
            toggle_swap_state(host);
            return Flow::Continue;
        }

        if !SWAP_ENABLED.load(Ordering::Relaxed) {
            return Flow::Continue;
        }

        // Если комбо уже запущено, игнорируем его собственные синтетические клики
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

            let source_slot = host.setting_f64("source_slot").unwrap_or(1.0).round() as u8;
            let slot_ok = if source_slot == 0 {
                true
            } else {
                current_slot_1_based == source_slot
            };

            let target_slot =
                (host.setting_f64("target_slot").unwrap_or(6.0).round() as u8).clamp(1, 9);

            if slot_ok && current_slot_1_based != target_slot && current_slot_1_based != 0 {
                // НЕ меняем слот прямо сейчас!
                // Даём первому клику ударить топором и ставим этап 1 в очередь
                SAVED_SOURCE_SLOT.store(current_slot_1_based, Ordering::Relaxed);
                COMBO_STAGE.store(1, Ordering::Relaxed);
            }
        }

        Flow::Continue
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        let stage = COMBO_STAGE.load(Ordering::Relaxed);
        if stage == 0 {
            return;
        }

        match stage {
            1 => {
                // Тик 1 после удара топором: переключаемся на слот с булавой
                let target_slot =
                    (host.setting_f64("target_slot").unwrap_or(6.0).round() as u8).clamp(1, 9);
                let target_mapping = format!("key.hotbar.{}", target_slot);
                let _ = host.click_mapping(&target_mapping);

                COMBO_STAGE.store(2, Ordering::Relaxed);
            }
            2 => {
                // Тик 2: слот уже переключён, наносим второй удар булавой
                let _ = host.click_mapping("key.attack");

                if host.setting_bool("auto_return").unwrap_or(true) {
                    COMBO_STAGE.store(3, Ordering::Relaxed);
                } else {
                    COMBO_STAGE.store(0, Ordering::Relaxed);
                }
            }
            3 => {
                // Тик 3: возвращаем исходный слот (топор)
                let return_slot = SAVED_SOURCE_SLOT.load(Ordering::Relaxed);
                if (1..=9).contains(&return_slot) {
                    let return_mapping = format!("key.hotbar.{}", return_slot);
                    let _ = host.click_mapping(&return_mapping);
                }
                COMBO_STAGE.store(0, Ordering::Relaxed);
            }
            _ => {
                COMBO_STAGE.store(0, Ordering::Relaxed);
            }
        }
    }
}
