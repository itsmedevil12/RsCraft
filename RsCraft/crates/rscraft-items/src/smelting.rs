//! 1.8.9 furnace smelting.
//!
//! The recipes and experience values below are taken from the private
//! `FurnaceRecipes` constructor. Only entries whose input and output are both
//! in this crate's tables are listed:
//!
//! | input | output | xp |
//! |---|---|---|
//! | iron ore | iron ingot | 0.7 |
//! | diamond ore | diamond | 1.0 |
//! | sand | glass | 0.1 |
//! | cobblestone | stone | 0.1 |
//! | log (any metadata) | charcoal (`coal` damage 1) | 0.15 |
//! | coal ore | coal | 0.1 |
//!
//! 1.8's `FurnaceRecipes.func_151396_a(Item, ...)` wraps the input in an
//! `ItemStack` with `Short.MAX_VALUE` damage, which its matcher treats as a
//! wildcard. That is why a log of any wood type smelts, and why the table's
//! `input_meta` is `None` for the block inputs. `SmeltingRecipe::output_stack`
//! produces the stack the furnace would place in its output slot.
//!
//! Fuel burn times are in [`crate::fuel`]; the furnace's own inventory/tick
//! loop is still out of scope. [`crate::generated::SMELTING_TABLE`] carries the
//! jar's remaining rows and is searched after this curated table.

use crate::Certainty;
use crate::item::ItemId;
use crate::stack::ItemStack;

/// One furnace recipe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmeltingRecipe {
    pub input: ItemId,
    /// `None` matches any metadata, like 1.8's `Short.MAX_VALUE` wildcard.
    pub input_meta: Option<u8>,
    pub output: ItemId,
    pub output_count: u8,
    pub output_damage: u16,
    pub experience: f32,
    pub certainty: Certainty,
}

impl SmeltingRecipe {
    /// The stack this recipe puts in the furnace output slot.
    pub fn output_stack(self) -> ItemStack {
        ItemStack::with_meta(self.output, self.output_count, self.output_damage)
    }
}

const fn recipe(
    input: ItemId,
    input_meta: Option<u8>,
    output: ItemId,
    output_count: u8,
    output_damage: u16,
    experience: f32,
) -> SmeltingRecipe {
    SmeltingRecipe {
        input,
        input_meta,
        output,
        output_count,
        output_damage,
        experience,
        certainty: Certainty::Certain,
    }
}

/// The smelting table.
pub static RECIPES: &[SmeltingRecipe] = &[
    recipe(ItemId::IRON_ORE, None, ItemId::IRON_INGOT, 1, 0, 0.7),
    recipe(ItemId::DIAMOND_ORE, None, ItemId::DIAMOND, 1, 0, 1.0),
    recipe(ItemId::SAND, None, ItemId::GLASS, 1, 0, 0.1),
    recipe(ItemId::COBBLESTONE, None, ItemId::STONE, 1, 0, 0.1),
    // `new ItemStack(Items.coal, 1, 1)` = charcoal for both log ids.
    recipe(ItemId::LOG, None, ItemId::COAL, 1, 1, 0.15),
    recipe(ItemId::COAL_ORE, None, ItemId::COAL, 1, 0, 0.1),
];

/// The whole smelting table.
pub fn smelting_recipes() -> &'static [SmeltingRecipe] {
    RECIPES
}

/// Find the recipe for an input id and metadata value.
pub fn smelting(input: ItemId, meta: u8) -> Option<&'static SmeltingRecipe> {
    RECIPES
        .iter()
        .chain(crate::generated::SMELTING_TABLE.iter())
        .find(|recipe| recipe.input == input && recipe.input_meta.is_none_or(|m| m == meta))
}

/// Smelt one item, returning the output stack if there is a recipe.
pub fn smelt(input: ItemId, meta: u8) -> Option<ItemStack> {
    smelting(input, meta).map(|recipe| recipe.output_stack())
}

/// Recipes whose values are flagged uncertain, with the reason.
pub fn uncertain() -> impl Iterator<Item = (&'static str, &'static str)> {
    RECIPES.iter().filter_map(|recipe| {
        recipe
            .certainty
            .reason()
            .map(|reason| (crate::name(recipe.input), reason))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ore_and_block_recipes_match_the_jar() {
        assert_eq!(
            smelt(ItemId::IRON_ORE, 0),
            Some(ItemStack::new(ItemId::IRON_INGOT, 1))
        );
        assert_eq!(
            smelt(ItemId::DIAMOND_ORE, 0),
            Some(ItemStack::new(ItemId::DIAMOND, 1))
        );
        assert_eq!(
            smelt(ItemId::SAND, 0),
            Some(ItemStack::new(ItemId::GLASS, 1))
        );
        assert_eq!(
            smelt(ItemId::COBBLESTONE, 0),
            Some(ItemStack::new(ItemId::STONE, 1))
        );
    }

    #[test]
    fn coal_ore_makes_coal_and_logs_make_charcoal() {
        assert_eq!(
            smelt(ItemId::COAL_ORE, 0),
            Some(ItemStack::with_meta(ItemId::COAL, 1, 0))
        );
        // 1.8 accepts any log metadata, so oak/spruce/birch/jungle all work.
        for meta in 0..4 {
            assert_eq!(
                smelt(ItemId::LOG, meta),
                Some(ItemStack::with_meta(ItemId::COAL, 1, 1)),
                "log meta {meta}"
            );
        }
    }

    #[test]
    fn experience_values_match_the_jar() {
        let expected = [
            (ItemId::IRON_ORE, 0.7),
            (ItemId::DIAMOND_ORE, 1.0),
            (ItemId::SAND, 0.1),
            (ItemId::COBBLESTONE, 0.1),
            (ItemId::LOG, 0.15),
            (ItemId::COAL_ORE, 0.1),
        ];
        for (input, xp) in expected {
            let recipe = smelting(input, 0).unwrap();
            assert!((recipe.experience - xp).abs() < 1e-6, "{input}");
        }
    }

    #[test]
    fn unknown_inputs_and_wrong_metadata_do_not_smelt() {
        assert_eq!(smelt(ItemId::DIRT, 0), None);
        assert_eq!(smelt(ItemId::IRON_INGOT, 0), None);
        assert_eq!(smelt(ItemId::new(999), 0), None);
        // A non-wildcard recipe would reject other metadata; every block input
        // here is a wildcard, so this only checks the wildcard path.
        assert!(smelting(ItemId::LOG, 15).is_some());
    }

    #[test]
    fn all_recipes_are_reachable_and_have_an_output() {
        assert!(!RECIPES.is_empty());
        for recipe in RECIPES {
            assert!(!recipe.output_stack().is_empty(), "{recipe:?}");
            assert!(
                smelting(recipe.input, recipe.input_meta.unwrap_or(0)).is_some(),
                "{recipe:?}"
            );
        }
    }

    #[test]
    fn no_smelting_values_are_flagged_uncertain() {
        assert_eq!(uncertain().count(), 0);
    }
}
