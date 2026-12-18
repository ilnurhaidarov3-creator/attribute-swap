use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use mod_api::{
    ClientAttackTargetEvent, ClientHost, ClientTickPostEvent, Flow, Hooks,
    KeyMappingPreEvent, KeyRegistration, Registrar, RegistrationContext, SettingSpec,
    Text,
};

// Состояние мода
static SWAP_ENABLED: AtomicBool = AtomicBool::new(false);

// Флаг: была ли нажата кнопка атаки (левая или правая) в этом тике
static TRIGGER_ATTACK_PRESSED: AtomicBool = AtomicBool::new(false);

// Для режима after_hit: целевой слот (1..=9), который нужно переключить в client_tick_post
static PENDING_AFTER_HIT_SLOT: AtomicU8 = AtomicU8::new(0);

// Для auto_return: исходный слот (1..=9) и задержка
static PENDING_RETURN_SLOT: AtomicU8 = AtomicU8::new(0);
static RETURN_DELAY_TICKS: AtomicU8 = AtomicU8::new(0);

#[derive(Default)]
pub struct AttributeSwapMod;

fn toggle_swap_state(host: &mut dyn ClientHost) {
    let next = !SWAP_ENABLED.load(Ordering::Relaxed);
    SWAP_ENABLED.store(next, Ordering::Relaxed);

    // Сбрасываем все ожидающие действия при переключении
    PENDING_AFTER_HIT_SLOT.store(0, Ordering::Relaxed);
    PENDING_RETURN_SLOT.store(0, Ordering::Relaxed);
    RETURN_DELAY_TICKS.store(0, Ordering::Relaxed);
    TRIGGER_ATTACK_PRESSED.store(false, Ordering::Relaxed);

    let status_text = if next {
        "§aAttribute Swap: ON"
    } else {
        "§cAttribute Swap: OFF"
    };
    let _ = host.show_action_bar(Text::literal(status_text));
}

/// Проверяет, соответствует ли текущий слот условиям `source_slot`.
fn source_slot_matches(host: &dyn ClientHost) -> bool {
    let current_slot_1_based = host
        .local_player()
        .and_then(|p| p.selected_slot(host))
        .map(|s| (s as u8) + 1)
        .unwrap_or(0);

    let source_slot = host.setting_f64("source_slot").unwrap_or(0.0).round() as u8;
    if source_slot == 0 {
        true // 0 означает "любой слот"
    } else {
        current_slot_1_based == source_slot
    }
}

/// Возвращает целевой слот (1..=9), приведённый к диапазону 1..=9.
fn target_slot(host: &dyn ClientHost) -> u8 {
    (host.setting_f64("target_slot").unwrap_or(6.0).round() as u8).clamp(1, 9)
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
            0.0,
        ));

        let _ = r.register_setting(SettingSpec::toggle(
            "auto_return",
            "attribute_swap.setting.auto_return",
            false,
        ));

        // Настройка времени переключения
        let _ = r.register_setting(SettingSpec::choice(
            "swap_timing",
            "attribute_swap.setting.swap_timing",
            [
                "attribute_swap.option.after_hit",
                "attribute_swap.option.before_hit",
            ],
            0,
        ));
    }

    /// Обрабатывает нажатие клавиши-переключателя (toggle) и определяет, была ли нажата кнопка атаки.
    fn key_mapping_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut KeyMappingPreEvent<'_>,
    ) -> Flow {
        if !event.pressed {
            return Flow::Continue;
        }

        // Проверяем, что это наш бинд toggle
        if event.mapping.ends_with("toggle") && event.mapping.contains("attribute_swap") {
            toggle_swap_state(host);
            return Flow::Continue;
        }

        // Если мод выключен, дальнейшие проверки не нужны
        if !SWAP_ENABLED.load(Ordering::Relaxed) {
            return Flow::Continue;
        }

        // Определяем, какая кнопка должна быть триггером (0 = левая, 1 = правая)
        let trigger_idx = host.setting_choice("trigger_button").unwrap_or(0);
        let expected_mapping = if trigger_idx == 1 { "key.use" } else { "key.attack" };

        // Если нажата ожидаемая кнопка, устанавливаем флаг для client_attack_target
        if event.mapping == expected_mapping {
            TRIGGER_ATTACK_PRESSED.store(true, Ordering::Relaxed);
        }

        Flow::Continue
    }

    /// Центральный хук для атаки. Здесь реализуется логика before_hit и after_hit.
    fn client_attack_target(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientAttackTargetEvent<'_>,
    ) -> Flow {
        // Мод выключен, нет целей для атаки или не была нажата нужная кнопка
        if !SWAP_ENABLED.load(Ordering::Relaxed) || event.targets.is_empty() {
            return Flow::Continue;
        }

        // Проверяем, что атака была инициирована нужной кнопкой (левой или правой)
        if !TRIGGER_ATTACK_PRESSED.load(Ordering::Relaxed) {
            return Flow::Continue;
        }
        // Сбрасываем флаг, так как атака уже обработана
        TRIGGER_ATTACK_PRESSED.store(false, Ordering::Relaxed);

        if !source_slot_matches(host) {
            return Flow::Continue;
        }

        let target = target_slot(host);
        let timing = host.setting_choice("swap_timing").unwrap_or(0);

        // Сохраняем исходный слот ДО переключения, если включен auto_return
        let original_slot = if host.setting_bool("auto_return").unwrap_or(false) {
            host.local_player()
                .and_then(|p| p.selected_slot(host))
                .map(|s| (s as u8) + 1)
        } else {
            None
        };

        if timing == 1 {
            // before_hit: переключаем слот немедленно, чтобы удар нанесся целевым предметом.
            let _ = host.select_hotbar_slot(target - 1);

            // Если включен auto_return, запоминаем исходный слот для возврата
            if let Some(orig) = original_slot {
                PENDING_RETURN_SLOT.store(orig, Ordering::Relaxed);
                RETURN_DELAY_TICKS.store(1, Ordering::Relaxed);
            }
        } else {
            // after_hit: удар проходит исходным предметом. Переключение слота произойдет в client_tick_post.
            PENDING_AFTER_HIT_SLOT.store(target, Ordering::Relaxed);

            // Если включен auto_return, запоминаем исходный слот
            if let Some(orig) = original_slot {
                PENDING_RETURN_SLOT.store(orig, Ordering::Relaxed);
                RETURN_DELAY_TICKS.store(2, Ordering::Relaxed); // Задержка: 1 тик на after_hit + 1 тик на возврат
            }
        }

        Flow::Continue
    }

    /// Выполняет отложенные действия: переключение слота после удара (after_hit) и возврат слота (auto_return).
    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        // 1. Обработка after_hit: переключаем слот, если был запрос
        let pending_slot = PENDING_AFTER_HIT_SLOT.load(Ordering::Relaxed);
        if pending_slot != 0 {
            PENDING_AFTER_HIT_SLOT.store(0, Ordering::Relaxed);
            let _ = host.select_hotbar_slot(pending_slot - 1);
        }

        // 2. Обработка auto_return: возвращаем слот через заданную задержку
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
        let _ = host.select_hotbar_slot(return_slot - 1);
    }
}
