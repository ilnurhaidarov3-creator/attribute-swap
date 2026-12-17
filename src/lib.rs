use horizon_mod_api::prelude::*;

#[horizon_mod]
pub struct MaceSwapMod;

impl ClientMod for MaceSwapMod {
    fn on_init(&mut self, ctx: &mut ClientContext) {
        ctx.register_attack_hook(|event| {
            // 1. Проверяем, что активен 1-й слот (индекс 0)
            if event.player().selected_slot() != 0 {
                return;
            }

            // 2. Проверяем, что цель под прицелом — сущность (моб/игрок), а не блок.
            // Благодаря этому при копании киркой или клике по земле слот не переключится.
            if !event.target().is_entity() {
                return;
            }

            // 3. Проверяем, что в 6-м слоте (индекс 5) действительно лежит булава
            if let Some(item) = event.player().hotbar_stack(5) {
                if item.id() == "minecraft:mace" {
                    // Активируем 6-й слот (индекс 5) перед ударом
                    event.player_mut().set_selected_slot(5);
                }
            }
        });
    }
}
