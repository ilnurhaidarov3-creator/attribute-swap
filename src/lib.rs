use mod_api::{self, AttackEntityEvent, Flow, Hooks, ServerHost};

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn attack_entity(&self, host: &mut dyn ServerHost, _event: &mut AttackEntityEvent<'_>) -> Flow {
        host.players().non_existent_method();
        Flow::Continue
    }
}
