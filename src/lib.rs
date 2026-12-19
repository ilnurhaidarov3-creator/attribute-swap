use mod_api::{
    ClientAttackTargetEvent, ClientHost, ClientTickPostEvent, Flow, Hooks, InputKeyEvent,
    KeyAction, KeyMappingPreEvent, KeyRegistration, Registrar, RegistrationContext, SettingSpec,
    Text,
};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

static MOD_ENABLED: AtomicBool = AtomicBool::new(false);
static SYNTHETIC_INPUT: AtomicBool = AtomicBool::new(false);
static TOGGLED_THIS_TICK: AtomicBool = AtomicBool::new(false);

// Этапы выполнения комбо:
// 0 = ожидание атаки по цели
// 1 = (Attribute Swap) слот сменён -> наносим удар целевым слотом
// 2 = (Stun Slam) удар топором прошёл -> меняем слот на булаву и наносим второй удар
// 3 = удар завершён -> возвращаем исходный слот (если включён auto_return)
static STAGE: AtomicU8 = AtomicU8::new(0);
static SAVED_SLOT: AtomicU8 = AtomicU8::new(0);

#[derive(Default)]
pub struct AttributeSwapMod;

fn reset_combo() {
    STAGE.store(0, Ordering::Relaxed);
    SAVED_SLOT.store(0, Ordering::Relaxed);
    SYNTHETIC_INPUT.store(false, Ordering::Relaxed);
}

fn toggle_mod(host: &mut dyn ClientHost) {
    if TOGGLED_THIS_TICK.swap(true, Ordering::Relaxed) {
        return;
    }

    let next = !MOD_ENABLED.load(Ordering::Relaxed);
    MOD_ENABLED.store(next, Ordering::Relaxed);
    reset_combo();

    let mode_idx = host.setting_choice("mode").unwrap_or(1);
    let mode_label = if mode_idx == 0 {
        "Attribute Swap"
    } else {
        "Stun Slam"
    };

    let msg = if next {
        format!("[{mode_label}] ON")
    } else {
        format!("[{mode_label}] OFF")
    };
    let _ = host.show_action_bar(Text::literal(&msg));
}

#[mod_api::horizon_mod]
impl Hooks for AttributeSwapMod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        r.register_key_mapping(
            KeyRegistration::new("toggle", "key.keyboard.r").label("key.attribute_swap.toggle"),
        );

        let _ = r.register_setting(SettingSpec::choice(
            "mode",
            "attribute_swap.setting.mode",
            [
                "attribute_swap.mode.attribute_swap",
                "attribute_swap.mode.stun_slam",
            ],
            1,
        ));

        let _ = r.register_setting(SettingSpec::range(
            "source_slot",
            "attribute_swap.setting.source_slot",
            0.0,
            9.0,
            1.0,
            0.0,
        ));

        let _ = r.register_setting(SettingSpec::range(
            "target_slot",
            "attribute_swap.setting.target_slot",
            1.0,
            9.0,
            1.0,
            6.0,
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

        if event.mapping == "toggle"
            || event.mapping.ends_with(".toggle")
            || event.mapping.ends_with(":toggle")
        {
            toggle_mod(host);
        }

        Flow::Continue
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action == KeyAction::Press && host.playing() && event.key == "key.keyboard.r" {
            toggle_mod(host);
        }
    }

    /// Срабатывает только при реальной атаке по сущности под прицелом (client_attack_target)
    fn client_attack_target(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientAttackTargetEvent,
    ) -> Flow {
        // Если это синтетический удар самого мода или мод выключен — пропускаем без вмешательства
        if SYNTHETIC_INPUT.load(Ordering::Relaxed)
            || !MOD_ENABLED.load(Ordering::Relaxed)
            || !host.playing()
        {
            return Flow::Continue;
        }

        // Игнорируем удары по воздуху/блокам (когда список целей пуст)
        if event.targets.is_empty() {
            return Flow::Continue;
        }

        // Если комбо уже в процессе, не перезапускаем его
        if STAGE.load(Ordering::Relaxed) != 0 {
            return Flow::Continue;
        }

        let current_slot = host
            .local_player()
            .and_then(|p| p.selected_slot(host))
            .map(|s| (s as u8) + 1)
            .unwrap_or(0);

        let source_slot = host.setting_f64("source_slot").unwrap_or(0.0).round() as u8;
        let slot_ok = source_slot == 0 || current_slot == source_slot;
        let target_slot =
            (host.setting_f64("target_slot").unwrap_or(6.0).round() as u8).clamp(1, 9);

        if !slot_ok || !(1..=9).contains(&current_slot) || current_slot == target_slot {
            return Flow::Continue;
        }

        SAVED_SLOT.store(current_slot, Ordering::Relaxed);
        let mode_idx = host.setting_choice("mode").unwrap_or(1);

        if mode_idx == 0 {
            // Режим Attribute Swap:
            // Переключаем слот на целевой и отменяем текущий удар (Flow::Cancel),
            // чтобы на следующем тике удар прошёл уже по новому слоту
            let hotbar_key = format!("key.hotbar.{target_slot}");
            let _ = host.click_mapping(&hotbar_key);
            STAGE.store(1, Ordering::Relaxed);
            return Flow::Cancel;
        }

        // Режим Stun Slam:
        // Пропускаем первый удар топором (снимаем щит), а на следующем тике бьём булавой
        STAGE.store(2, Ordering::Relaxed);
        Flow::Continue
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        TOGGLED_THIS_TICK.store(false, Ordering::Relaxed);

        if !MOD_ENABLED.load(Ordering::Relaxed) || !host.playing() {
            if STAGE.load(Ordering::Relaxed) != 0 {
                reset_combo();
            }
            return;
        }

        let stage = STAGE.load(Ordering::Relaxed);
        if stage == 0 {
            return;
        }

        match stage {
            1 => {
                // Attribute Swap: слот переключён, наносим удар целевым предметом
                SYNTHETIC_INPUT.store(true, Ordering::Relaxed);
                let _ = host.click_mapping("key.attack");
                SYNTHETIC_INPUT.store(false, Ordering::Relaxed);

                if host.setting_bool("auto_return").unwrap_or(true) {
                    STAGE.store(3, Ordering::Relaxed);
                } else {
                    reset_combo();
                }
            }
            2 => {
                // Stun Slam: топор сбил щит, переключаемся на булаву и бьём
                let target_slot =
                    (host.setting_f64("target_slot").unwrap_or(6.0).round() as u8).clamp(1, 9);
                let hotbar_key = format!("key.hotbar.{target_slot}");

                SYNTHETIC_INPUT.store(true, Ordering::Relaxed);
                let _ = host.click_mapping(&hotbar_key);
                let _ = host.click_mapping("key.attack");
                SYNTHETIC_INPUT.store(false, Ordering::Relaxed);

                if host.setting_bool("auto_return").unwrap_or(true) {
                    STAGE.store(3, Ordering::Relaxed);
                } else {
                    reset_combo();
                }
            }
            3 => {
                // Возврат на исходный слот
                let return_slot = SAVED_SLOT.load(Ordering::Relaxed);
                if (1..=9).contains(&return_slot) {
                    let hotbar_key = format!("key.hotbar.{return_slot}");
                    let _ = host.click_mapping(&hotbar_key);
                }
                reset_combo();
            }
            _ => reset_combo(),
        }
    }
}
