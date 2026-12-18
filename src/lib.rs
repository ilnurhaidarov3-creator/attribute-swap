use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use mod_api::{
    ClientAttackTargetEvent, ClientHost, ClientTickPostEvent, Flow, Hooks,
    InputKeyEvent, KeyAction, KeyRegistration, Registrar, RegistrationContext,
    SettingSpec, Text,
};

static SWAP_ENABLED: AtomicBool = AtomicBool::new(false);
static TRIGGER_ATTACK_PRESSED: AtomicBool = AtomicBool::new(false);
static PENDING_AFTER_HIT_SLOT: AtomicU8 = AtomicU8::new(0);
static PENDING_RETURN_SLOT: AtomicU8 = AtomicU8::new(0);
static RETURN_DELAY_TICKS: AtomicU8 = AtomicU8::new(0);

#[derive(Default)]
pub struct AttributeSwapMod;

fn toggle_swap_state(host: &mut dyn ClientHost) {
    let next = !SWAP_ENABLED.load(Ordering::Relaxed);
    SWAP_ENABLED.store(next, Ordering::Relaxed);
    PENDING_AFTER_HIT_SLOT.store(0, Ordering::Relaxed);
    PENDING_RETURN_SLOT.store(0, Ordering::Relaxed);
    RETURN_DELAY_TICKS.store(0, Ordering::Relaxed);
    TRIGGER_ATTACK_PRESSED.store(false, Ordering::Relaxed);

    let status_text = if next { "§aAttribute Swap: ON" } else { "§cAttribute Swap: OFF" };
    let _ = host.show_action_bar(Text::literal(status_text));
}

// ... source_slot_matches и target_slot без изменений

#[mod_api::horizon_mod]
impl Hooks for AttributeSwapMod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let _ = r.register_key_mapping(
            KeyRegistration::new("toggle", "key.keyboard.r")
                .label("key.attribute_swap.toggle"),
        );
        // ... остальные настройки без изменений
    }

    // ❗ ВМЕСТО key_mapping_pre используем input_key для toggle
    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action != KeyAction::Press || !host.playing() {
            return;
        }

        // Toggle по R
        if event.key == "key.keyboard.r" {
            toggle_swap_state(host);
            return;
        }

        // Если мод выключен — дальше не идём
        if !SWAP_ENABLED.load(Ordering::Relaxed) {
            return;
        }

        // Определяем триггер (левая или правая кнопка мыши)
        let trigger_idx = host.setting_choice("trigger_button").unwrap_or(0);
        let trigger_key = if trigger_idx == 1 { "key.mouse.right" } else { "key.mouse.left" };

        if event.key == trigger_key {
            TRIGGER_ATTACK_PRESSED.store(true, Ordering::Relaxed);
        }
    }

    // client_attack_target теперь проверяет флаг, установленный в input_key
    fn client_attack_target(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientAttackTargetEvent<'_>,
    ) -> Flow {
        if !SWAP_ENABLED.load(Ordering::Relaxed) || event.targets.is_empty() {
            return Flow::Continue;
        }
        if !TRIGGER_ATTACK_PRESSED.load(Ordering::Relaxed) {
            return Flow::Continue;
        }
        TRIGGER_ATTACK_PRESSED.store(false, Ordering::Relaxed);

        if !source_slot_matches(host) {
            return Flow::Continue;
        }

        let target = target_slot(host);
        let timing = host.setting_choice("swap_timing").unwrap_or(0);
        let original_slot = if host.setting_bool("auto_return").unwrap_or(false) {
            host.local_player()
                .and_then(|p| p.selected_slot(host))
                .map(|s| (s as u8) + 1)
        } else {
            None
        };

        if timing == 1 {
            let _ = host.select_hotbar_slot(target - 1);
            if let Some(orig) = original_slot {
                PENDING_RETURN_SLOT.store(orig, Ordering::Relaxed);
                RETURN_DELAY_TICKS.store(1, Ordering::Relaxed);
            }
        } else {
            PENDING_AFTER_HIT_SLOT.store(target, Ordering::Relaxed);
            if let Some(orig) = original_slot {
                PENDING_RETURN_SLOT.store(orig, Ordering::Relaxed);
                RETURN_DELAY_TICKS.store(2, Ordering::Relaxed);
            }
        }

        Flow::Continue
    }

    // client_tick_post без изменений
}
