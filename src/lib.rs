use mod_api::{self, AttackEntityEvent, Flow, Hooks, ServerHost};

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn attack_entity(&self, host: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>) -> Flow {
        let _check_kind: () = event.kind;
        for player in host.players() {
            if player.selected_slot(host) == Some(0) {
                let inv = player.inventory(host);
                let _check_inv: () = inv;
                player.set_selected_slot(host, 5);
            }
        }
        Flow::Continue
    }
}
