use mod_api::{self, ClientHost, Flow, Hooks};

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn non_existent_hook(&self, _host: &mut dyn ClientHost) -> Flow {
        Flow::Continue
    }
}
