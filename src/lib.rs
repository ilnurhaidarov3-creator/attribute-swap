use mod_api::{self, AttackEntityEvent, Flow, Hooks, ServerHost};

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn attack_entity(&self, host: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>) -> Flow {
        if let Some(player) = host.player(event.player) {
            if player.selected_slot(host) == 0 {
                if let Some(stack) = player.inventory_stack(host, 5) {
                    if stack.item() == "minecraft:mace" {
                        player.set_selected_slot(host, 5);
                    }
                }
            }
        }
        Flow::Continue
    }
}
