use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use mod_api::{
    ClientHost, ClientTickPostEvent, Flow, Hooks, KeyMappingPreEvent, KeyRegistration,
    Registrar, RegistrationContext, SettingSpec, Text,
};

static SWAP_ENABLED: AtomicBool = AtomicBool::new(false);
static PENDING_SWAP_SLOT: AtomicU8 = AtomicU8::new(0);
static PENDING_RETURN_SLOT: AtomicU8 = AtomicU8::new(0);
static RETURN_DELAY_TICKS: AtomicU8 = AtomicU8::new(0);

#[derive(Default)]
pub struct AttributeSwapMod;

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
            0.0,
        ));

        let _ = r.register_setting(SettingSpec::toggle(
            "auto_return",
            "attribute_swap.setting.auto_return",
            false,
        ));
    }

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

            if slot_ok && current_slot_1_based != target_slot {
                // НЕ переключаем до удара! Запоминаем слот, чтобы переключить сразу ПОСЛЕ удара топором
                PENDING_SWAP_SLOT.store(target_slot, Ordering::Relaxed);

                if host.setting_bool("auto_return").unwrap_or(false) && current_slot_1_based != 0 {
                    PENDING_RETURN_SLOT.store(current_slot_1_based, Ordering::Relaxed);
                    RETURN_DELAY_TICKS.store(1, Ordering::Relaxed);
                }
            }
        }

        Flow::Continue
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        // 1. Проверка нажатия бинда вкл/выкл мода
        while host.consume_click("attribute_swap", "toggle") {
            let next = !SWAP_ENABLED.load(Ordering::Relaxed);
            SWAP_ENABLED.store(next, Ordering::Relaxed);
            PENDING_SWAP_SLOT.store(0, Ordering::Relaxed);
            PENDING_RETURN_SLOT.store(0, Ordering::Relaxed);

            let status_text = if next {
                "§aAttribute Swap: ON"
            } else {
                "§cAttribute Swap: OFF"
            };
            let _ = host.show_action_bar(Text::literal(status_text));
        }

        // 2. Свап ПОСЛЕ того, как в этом тике прошёл удар топором (пробил щит)
        let swap_slot = PENDING_SWAP_SLOT.swap(0, Ordering::Relaxed);
        if swap_slot != 0 {
            let target_mapping = format!("key.hotbar.{}", swap_slot);
            let _ = host.click_mapping(&target_mapping);
            return;
        }

        // 3. Автовозврат на исходный слот (если включён)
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
