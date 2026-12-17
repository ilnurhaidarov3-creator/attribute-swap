use mod_api::{self, AttackEntityEvent, Flow, Hooks, ServerHost};

#[derive(Default)]
struct MaceSwap;

#[mod_api::horizon_mod]
impl Hooks for MaceSwap {
    fn attack_entity(&self, host: &mut dyn ServerHost, _event: &mut AttackEntityEvent<'_>) -> Flow {
        let Some(player) = host.players().acting_player() else {
            return Flow::Continue;
        };

        // Если активен 1-й слот (индекс 0) — переключаем на 6-й слот (индекс 5)
        if player.selected_slot(host) == Some(0) {
            let _ = player.set_selected_slot(host, 5);
        }

        Flow::Continue
    }
}
