//! 1.8.9 crafting: shaped and shapeless recipes on a 3×3 grid.
//!
//! The matcher follows `ShapedRecipes.matches` and
//! `ShapelessRecipes.matches`:
//!
//! * A shaped recipe may sit anywhere in the grid. Every cell the recipe does
//!   not cover must be empty.
//! * 1.8's shaped matcher tries both the pattern and its mirror image
//!   unconditionally (`checkMatch(inv, i, j, true)` and `…, false`), so a
//!   mirrored pattern always matches. There is no `mirrored` flag as in later
//!   versions.
//! * Shapeless recipes are a multiset match: each occupied cell consumes one
//!   unused ingredient, and every ingredient must be used.
//! * An ingredient matches on item id and, when it names metadata, the
//!   stack's metadata/damage. Stack counts are not part of matching.
//!
//! Crafting consumes one item per covered cell. Recipe outputs and ingredients
//! are the first survival set; furnace smelting is not here.

use crate::item::ItemId;
use crate::stack::ItemStack;

/// Width and height of the crafting grid.
pub const GRID_SIZE: usize = 3;

/// One thing a recipe accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ingredient {
    pub item: ItemId,
    /// `None` matches any metadata, like 1.8's wildcard `32767`.
    pub meta: Option<u8>,
}

impl Ingredient {
    /// Any metadata.
    pub const fn new(item: ItemId) -> Self {
        Self { item, meta: None }
    }

    /// A specific metadata value.
    pub const fn with_meta(item: ItemId, meta: u8) -> Self {
        Self {
            item,
            meta: Some(meta),
        }
    }

    pub fn matches(&self, stack: &ItemStack) -> bool {
        self.item == stack.item()
            && self
                .meta
                .is_none_or(|meta| stack.damage() == u16::from(meta))
    }
}

/// A 3×3 crafting grid. Row 0 is the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CraftingGrid {
    slots: [[Option<ItemStack>; GRID_SIZE]; GRID_SIZE],
}

impl Default for CraftingGrid {
    fn default() -> Self {
        Self {
            slots: [[None; GRID_SIZE]; GRID_SIZE],
        }
    }
}

impl CraftingGrid {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, row: usize, col: usize) -> Option<ItemStack> {
        self.slots.get(row)?.get(col).copied().flatten()
    }

    pub fn set(&mut self, row: usize, col: usize, stack: Option<ItemStack>) {
        if row < GRID_SIZE && col < GRID_SIZE {
            self.slots[row][col] = stack.filter(|s| !s.is_empty());
        }
    }

    pub fn clear(&mut self) {
        self.slots = [[None; GRID_SIZE]; GRID_SIZE];
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().flatten().all(Option::is_none)
    }

    /// How many cells hold an item.
    pub fn occupied(&self) -> usize {
        self.slots.iter().flatten().flatten().count()
    }

    pub(crate) fn take_one(&mut self, row: usize, col: usize) {
        let Some(stack) = self.get(row, col) else {
            return;
        };
        let left = stack.count() - 1;
        self.set(
            row,
            col,
            if left == 0 {
                None
            } else {
                Some(stack.with_count(left))
            },
        );
    }
}

/// Where a shaped recipe was found in the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapedMatch {
    pub row: usize,
    pub col: usize,
    pub mirrored: bool,
}

/// A shaped recipe: `width * height` ingredients in row-major order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedRecipe {
    pub width: usize,
    pub height: usize,
    pub pattern: &'static [Option<Ingredient>],
    /// `(item, count)`; turned into a stack by [`Recipe::result`].
    pub result: (ItemId, u8),
}

impl ShapedRecipe {
    pub fn matches(&self, grid: &CraftingGrid) -> bool {
        self.find_match(grid).is_some()
    }

    /// The first offset (row-major) at which the recipe, or its mirror,
    /// matches. This is the match that [`Recipe::consume`] acts on.
    pub fn find_match(&self, grid: &CraftingGrid) -> Option<ShapedMatch> {
        if self.width == 0 || self.height == 0 || self.width > GRID_SIZE || self.height > GRID_SIZE
        {
            return None;
        }
        for row in 0..=(GRID_SIZE - self.height) {
            for col in 0..=(GRID_SIZE - self.width) {
                for mirrored in [false, true] {
                    if self.matches_at(grid, row, col, mirrored) {
                        return Some(ShapedMatch { row, col, mirrored });
                    }
                }
            }
        }
        None
    }

    /// Find a match that fits wholly inside a `size × size` grid (2 for the
    /// player inventory, 3 for a crafting table).
    pub fn find_match_within(&self, grid: &CraftingGrid, size: usize) -> Option<ShapedMatch> {
        let size = size.min(GRID_SIZE);
        if self.width == 0 || self.height == 0 || self.width > size || self.height > size {
            return None;
        }
        for row in 0..=(size - self.height) {
            for col in 0..=(size - self.width) {
                for mirrored in [false, true] {
                    if self.matches_at(grid, row, col, mirrored) {
                        return Some(ShapedMatch { row, col, mirrored });
                    }
                }
            }
        }
        None
    }

    fn matches_at(&self, grid: &CraftingGrid, row: usize, col: usize, mirrored: bool) -> bool {
        for grid_row in 0..GRID_SIZE {
            for grid_col in 0..GRID_SIZE {
                let actual = grid.get(grid_row, grid_col);
                let expected = if grid_row >= row
                    && grid_row < row + self.height
                    && grid_col >= col
                    && grid_col < col + self.width
                {
                    let recipe_row = grid_row - row;
                    let recipe_col = grid_col - col;
                    let index_col = if mirrored {
                        self.width - 1 - recipe_col
                    } else {
                        recipe_col
                    };
                    self.pattern[recipe_row * self.width + index_col]
                } else {
                    None
                };

                match (expected, actual) {
                    (None, None) => {}
                    (Some(ingredient), Some(stack)) if ingredient.matches(&stack) => {}
                    _ => return false,
                }
            }
        }
        true
    }

    pub(crate) fn consume(&self, grid: &mut CraftingGrid, found: ShapedMatch) {
        for recipe_row in 0..self.height {
            for recipe_col in 0..self.width {
                if self.pattern[recipe_row * self.width + recipe_col].is_none() {
                    continue;
                }
                let grid_col = if found.mirrored {
                    found.col + self.width - 1 - recipe_col
                } else {
                    found.col + recipe_col
                };
                grid.take_one(found.row + recipe_row, grid_col);
            }
        }
    }
}

/// A shapeless recipe: an unordered list of ingredients.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapelessRecipe {
    pub ingredients: &'static [Ingredient],
    /// `(item, count)`; turned into a stack by [`Recipe::result`].
    pub result: (ItemId, u8),
}

impl ShapelessRecipe {
    pub fn matches(&self, grid: &CraftingGrid) -> bool {
        self.matched_cells(grid).is_some()
    }

    /// The occupied grid cells matched to ingredients, or `None`.
    pub(crate) fn matched_cells(&self, grid: &CraftingGrid) -> Option<Vec<(usize, usize)>> {
        self.matched_cells_within(grid, GRID_SIZE)
    }

    /// Like [`Self::matched_cells`], but rejects any ingredient outside the
    /// accessible `size × size` corner.
    pub(crate) fn matched_cells_within(
        &self,
        grid: &CraftingGrid,
        size: usize,
    ) -> Option<Vec<(usize, usize)>> {
        let size = size.min(GRID_SIZE);
        if self.ingredients.len() > size * size {
            return None;
        }
        let mut used = vec![false; self.ingredients.len()];
        let mut cells = Vec::new();
        for row in 0..GRID_SIZE {
            for col in 0..GRID_SIZE {
                let Some(stack) = grid.get(row, col) else {
                    continue;
                };
                if row >= size || col >= size {
                    return None;
                }
                let index = self
                    .ingredients
                    .iter()
                    .enumerate()
                    .position(|(index, ingredient)| !used[index] && ingredient.matches(&stack))?;
                used[index] = true;
                cells.push((row, col));
            }
        }
        used.iter().all(|used| *used).then_some(cells)
    }
}

/// One entry of the recipe table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Recipe {
    Shaped(&'static ShapedRecipe),
    Shapeless(&'static ShapelessRecipe),
    /// A generated recipe; it can carry a metadata result.
    Table(&'static crate::data::TableRecipe),
}

impl Recipe {
    pub fn matches(&self, grid: &CraftingGrid) -> bool {
        match self {
            Self::Shaped(recipe) => recipe.matches(grid),
            Self::Shapeless(recipe) => recipe.matches(grid),
            Self::Table(recipe) => recipe.matches(grid),
        }
    }

    /// Whether this recipe fits and matches inside a `size × size` grid.
    pub fn matches_within(&self, grid: &CraftingGrid, size: usize) -> bool {
        match self {
            Self::Shaped(recipe) => recipe.find_match_within(grid, size).is_some(),
            Self::Shapeless(recipe) => recipe.matched_cells_within(grid, size).is_some(),
            Self::Table(recipe) => recipe.matches_within(grid, size),
        }
    }

    /// The item this recipe produces, before consumption.
    pub fn result(&self) -> ItemStack {
        match self {
            Self::Shaped(recipe) => {
                let (item, count) = recipe.result;
                ItemStack::new(item, count)
            }
            Self::Shapeless(recipe) => {
                let (item, count) = recipe.result;
                ItemStack::new(item, count)
            }
            Self::Table(recipe) => recipe.result(),
        }
    }

    /// Consume one item per covered cell. Assumes the recipe matched.
    fn consume(&self, grid: &mut CraftingGrid) {
        match self {
            Self::Shaped(recipe) => {
                if let Some(found) = recipe.find_match(grid) {
                    recipe.consume(grid, found);
                }
            }
            Self::Shapeless(recipe) => {
                if let Some(cells) = recipe.matched_cells(grid) {
                    for (row, col) in cells {
                        grid.take_one(row, col);
                    }
                }
            }
            Self::Table(recipe) => recipe.consume(grid),
        }
    }

    /// Like [`Self::consume`], restricted to a `size × size` grid.
    fn consume_within(&self, grid: &mut CraftingGrid, size: usize) {
        match self {
            Self::Shaped(recipe) => {
                if let Some(found) = recipe.find_match_within(grid, size) {
                    recipe.consume(grid, found);
                }
            }
            Self::Shapeless(recipe) => {
                if let Some(cells) = recipe.matched_cells_within(grid, size) {
                    for (row, col) in cells {
                        grid.take_one(row, col);
                    }
                }
            }
            Self::Table(recipe) => recipe.consume_within(grid, size),
        }
    }
}

// --- recipe table --------------------------------------------------------

const fn some(item: ItemId) -> Option<Ingredient> {
    Some(Ingredient::new(item))
}

const NONE: Option<Ingredient> = None;

// Shapeless: one log becomes four planks of the same wood type.
static PLANKS_FROM_LOG: ShapelessRecipe = ShapelessRecipe {
    ingredients: &[Ingredient::new(ItemId::LOG)],
    result: (ItemId::PLANKS, 4),
};

// Shaped: two planks stacked become four sticks.
static STICKS: ShapedRecipe = ShapedRecipe {
    width: 1,
    height: 2,
    pattern: &[some(ItemId::PLANKS), some(ItemId::PLANKS)],
    result: (ItemId::STICK, 4),
};

static CRAFTING_TABLE: ShapedRecipe = ShapedRecipe {
    width: 2,
    height: 2,
    pattern: &[
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
    ],
    result: (ItemId::CRAFTING_TABLE, 1),
};

static CHEST: ShapedRecipe = ShapedRecipe {
    width: 3,
    height: 3,
    pattern: &[
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
        NONE,
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
    ],
    result: (ItemId::CHEST, 1),
};

static FURNACE: ShapedRecipe = ShapedRecipe {
    width: 3,
    height: 3,
    pattern: &[
        some(ItemId::COBBLESTONE),
        some(ItemId::COBBLESTONE),
        some(ItemId::COBBLESTONE),
        some(ItemId::COBBLESTONE),
        NONE,
        some(ItemId::COBBLESTONE),
        some(ItemId::COBBLESTONE),
        some(ItemId::COBBLESTONE),
        some(ItemId::COBBLESTONE),
    ],
    result: (ItemId::FURNACE, 1),
};

static WOOD_PICKAXE: ShapedRecipe = ShapedRecipe {
    width: 3,
    height: 3,
    pattern: &[
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
        NONE,
        some(ItemId::STICK),
        NONE,
        NONE,
        some(ItemId::STICK),
        NONE,
    ],
    result: (ItemId::WOOD_PICKAXE, 1),
};

static STONE_PICKAXE: ShapedRecipe = ShapedRecipe {
    width: 3,
    height: 3,
    pattern: &[
        some(ItemId::COBBLESTONE),
        some(ItemId::COBBLESTONE),
        some(ItemId::COBBLESTONE),
        NONE,
        some(ItemId::STICK),
        NONE,
        NONE,
        some(ItemId::STICK),
        NONE,
    ],
    result: (ItemId::STONE_PICKAXE, 1),
};

static IRON_PICKAXE: ShapedRecipe = ShapedRecipe {
    width: 3,
    height: 3,
    pattern: &[
        some(ItemId::IRON_INGOT),
        some(ItemId::IRON_INGOT),
        some(ItemId::IRON_INGOT),
        NONE,
        some(ItemId::STICK),
        NONE,
        NONE,
        some(ItemId::STICK),
        NONE,
    ],
    result: (ItemId::IRON_PICKAXE, 1),
};

static DIAMOND_PICKAXE: ShapedRecipe = ShapedRecipe {
    width: 3,
    height: 3,
    pattern: &[
        some(ItemId::DIAMOND),
        some(ItemId::DIAMOND),
        some(ItemId::DIAMOND),
        NONE,
        some(ItemId::STICK),
        NONE,
        NONE,
        some(ItemId::STICK),
        NONE,
    ],
    result: (ItemId::DIAMOND_PICKAXE, 1),
};

static WOOD_SWORD: ShapedRecipe = ShapedRecipe {
    width: 1,
    height: 3,
    pattern: &[
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
        some(ItemId::STICK),
    ],
    result: (ItemId::WOOD_SWORD, 1),
};

static IRON_SWORD: ShapedRecipe = ShapedRecipe {
    width: 1,
    height: 3,
    pattern: &[
        some(ItemId::IRON_INGOT),
        some(ItemId::IRON_INGOT),
        some(ItemId::STICK),
    ],
    result: (ItemId::IRON_SWORD, 1),
};

static DIAMOND_SWORD: ShapedRecipe = ShapedRecipe {
    width: 1,
    height: 3,
    pattern: &[
        some(ItemId::DIAMOND),
        some(ItemId::DIAMOND),
        some(ItemId::STICK),
    ],
    result: (ItemId::DIAMOND_SWORD, 1),
};

static IRON_SHOVEL: ShapedRecipe = ShapedRecipe {
    width: 1,
    height: 3,
    pattern: &[
        some(ItemId::IRON_INGOT),
        some(ItemId::STICK),
        some(ItemId::STICK),
    ],
    result: (ItemId::IRON_SHOVEL, 1),
};

// 2 wide, so the always-on mirror matters: the reflected pattern also crafts.
static IRON_AXE: ShapedRecipe = ShapedRecipe {
    width: 2,
    height: 3,
    pattern: &[
        some(ItemId::IRON_INGOT),
        some(ItemId::IRON_INGOT),
        some(ItemId::IRON_INGOT),
        some(ItemId::STICK),
        NONE,
        some(ItemId::STICK),
    ],
    result: (ItemId::IRON_AXE, 1),
};

// Coal or charcoal (metadata wildcard) over a stick makes four torches.
static TORCH: ShapedRecipe = ShapedRecipe {
    width: 1,
    height: 2,
    pattern: &[some(ItemId::COAL), some(ItemId::STICK)],
    result: (ItemId::TORCH, 4),
};

static BOOKSHELF: ShapedRecipe = ShapedRecipe {
    width: 3,
    height: 3,
    pattern: &[
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
        some(ItemId::BOOK),
        some(ItemId::BOOK),
        some(ItemId::BOOK),
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
        some(ItemId::PLANKS),
    ],
    result: (ItemId::BOOKSHELF, 1),
};

static BREAD: ShapedRecipe = ShapedRecipe {
    width: 3,
    height: 1,
    pattern: &[
        some(ItemId::WHEAT),
        some(ItemId::WHEAT),
        some(ItemId::WHEAT),
    ],
    result: (ItemId::BREAD, 1),
};

static BRICKS: ShapedRecipe = ShapedRecipe {
    width: 2,
    height: 2,
    pattern: &[
        some(ItemId::BRICK),
        some(ItemId::BRICK),
        some(ItemId::BRICK),
        some(ItemId::BRICK),
    ],
    result: (ItemId::BRICKS, 1),
};

static IRON_BLOCK: ShapedRecipe = ShapedRecipe {
    width: 3,
    height: 3,
    pattern: &[
        some(ItemId::IRON_INGOT),
        some(ItemId::IRON_INGOT),
        some(ItemId::IRON_INGOT),
        some(ItemId::IRON_INGOT),
        some(ItemId::IRON_INGOT),
        some(ItemId::IRON_INGOT),
        some(ItemId::IRON_INGOT),
        some(ItemId::IRON_INGOT),
        some(ItemId::IRON_INGOT),
    ],
    result: (ItemId::IRON_BLOCK, 1),
};

static BOOK: ShapelessRecipe = ShapelessRecipe {
    ingredients: &[
        Ingredient::new(ItemId::PAPER),
        Ingredient::new(ItemId::PAPER),
        Ingredient::new(ItemId::PAPER),
        Ingredient::new(ItemId::LEATHER),
    ],
    result: (ItemId::BOOK, 1),
};

static FLINT_AND_STEEL: ShapelessRecipe = ShapelessRecipe {
    ingredients: &[
        Ingredient::new(ItemId::IRON_INGOT),
        Ingredient::new(ItemId::FLINT),
    ],
    result: (ItemId::FLINT_AND_STEEL, 1),
};

static IRON_INGOT_FROM_BLOCK: ShapelessRecipe = ShapelessRecipe {
    ingredients: &[Ingredient::new(ItemId::IRON_BLOCK)],
    result: (ItemId::IRON_INGOT, 9),
};

/// Every recipe this first table defines.
pub static RECIPES: &[Recipe] = &[
    Recipe::Shapeless(&PLANKS_FROM_LOG),
    Recipe::Shaped(&STICKS),
    Recipe::Shaped(&CRAFTING_TABLE),
    Recipe::Shaped(&CHEST),
    Recipe::Shaped(&FURNACE),
    Recipe::Shaped(&WOOD_PICKAXE),
    Recipe::Shaped(&STONE_PICKAXE),
    Recipe::Shaped(&IRON_PICKAXE),
    Recipe::Shaped(&DIAMOND_PICKAXE),
    Recipe::Shaped(&WOOD_SWORD),
    Recipe::Shaped(&IRON_SWORD),
    Recipe::Shaped(&DIAMOND_SWORD),
    Recipe::Shaped(&IRON_SHOVEL),
    Recipe::Shaped(&IRON_AXE),
    Recipe::Shaped(&TORCH),
    Recipe::Shaped(&BOOKSHELF),
    Recipe::Shaped(&BREAD),
    Recipe::Shaped(&BRICKS),
    Recipe::Shaped(&IRON_BLOCK),
    Recipe::Shapeless(&BOOK),
    Recipe::Shapeless(&FLINT_AND_STEEL),
    Recipe::Shapeless(&IRON_INGOT_FROM_BLOCK),
];

/// The recipe table.
pub fn recipes() -> &'static [Recipe] {
    RECIPES
}

/// The first recipe that matches, in table order (1.8 does the same).
pub fn find(grid: &CraftingGrid) -> Option<&'static Recipe> {
    RECIPES
        .iter()
        .chain(crate::data::TABLE_RECIPE_ENTRIES.iter())
        .find(|recipe| recipe.matches(grid))
}

/// The first recipe that matches and fits inside a `size × size` grid.
///
/// `size` is 2 for the player-inventory crafting square and 3 for a crafting
/// table. A 3×3-only recipe never matches a 2×2 grid even when its ingredients
/// would sit in the top-left corner, and no cell outside the accessible square
/// may be occupied.
pub fn find_within(grid: &CraftingGrid, size: usize) -> Option<&'static Recipe> {
    RECIPES
        .iter()
        .chain(crate::data::TABLE_RECIPE_ENTRIES.iter())
        .find(|recipe| recipe.matches_within(grid, size))
}

/// What the grid would produce, without consuming anything.
pub fn craft(grid: &CraftingGrid) -> Option<ItemStack> {
    find(grid).map(Recipe::result)
}

/// Craft and consume one item per covered cell, returning the result.
pub fn craft_and_consume(grid: &mut CraftingGrid) -> Option<ItemStack> {
    let recipe = find(grid)?;
    let result = recipe.result();
    recipe.consume(grid);
    Some(result)
}

/// What the grid would produce inside a `size × size` grid, without consuming.
pub fn craft_within(grid: &CraftingGrid, size: usize) -> Option<ItemStack> {
    find_within(grid, size).map(Recipe::result)
}

/// Craft and consume inside a `size × size` grid, returning the result.
pub fn craft_and_consume_within(grid: &mut CraftingGrid, size: usize) -> Option<ItemStack> {
    let recipe = find_within(grid, size)?;
    let result = recipe.result();
    recipe.consume_within(grid, size);
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(cells: &[(usize, usize, ItemId)]) -> CraftingGrid {
        let mut grid = CraftingGrid::new();
        for &(row, col, item) in cells {
            grid.set(row, col, Some(ItemStack::new(item, 1)));
        }
        grid
    }

    fn result_item(cells: &[(usize, usize, ItemId)]) -> Option<ItemStack> {
        craft(&grid(cells))
    }

    #[test]
    fn recipe_table_is_well_formed() {
        assert!(RECIPES.len() >= 20, "expected the full starter set");
        for recipe in RECIPES {
            match recipe {
                Recipe::Shaped(shaped) => {
                    assert!(shaped.width > 0 && shaped.width <= GRID_SIZE);
                    assert!(shaped.height > 0 && shaped.height <= GRID_SIZE);
                    assert_eq!(
                        shaped.pattern.len(),
                        shaped.width * shaped.height,
                        "pattern size for {:?}",
                        shaped.result
                    );
                    // At most one ingredient per cell, and the result fits.
                    let result = recipe.result();
                    assert!(result.count() >= 1 && result.count() <= result.max_stack_size());
                }
                Recipe::Shapeless(shapeless) => {
                    assert!(!shapeless.ingredients.is_empty());
                    assert!(shapeless.ingredients.len() <= GRID_SIZE * GRID_SIZE);
                    let result = recipe.result();
                    assert!(result.count() >= 1 && result.count() <= result.max_stack_size());
                }
                Recipe::Table(table) => {
                    let result = table.result();
                    assert!(result.count() >= 1 && result.count() <= result.max_stack_size());
                }
            }
        }
    }

    #[test]
    fn every_recipe_result_is_a_known_block_or_item() {
        for recipe in RECIPES {
            let result = recipe.result();
            assert_ne!(
                crate::name(result.item()),
                "unknown",
                "recipe result {:?} is not defined",
                result.item()
            );
        }
    }

    #[test]
    fn empty_grid_crafts_nothing() {
        assert_eq!(craft(&CraftingGrid::new()), None);
    }

    #[test]
    fn one_log_makes_four_planks_from_any_slot() {
        for row in 0..GRID_SIZE {
            for col in 0..GRID_SIZE {
                let mut grid = grid(&[(row, col, ItemId::LOG)]);
                assert_eq!(
                    craft_and_consume(&mut grid),
                    Some(ItemStack::new(ItemId::PLANKS, 4)),
                    "log at {row},{col} did not craft"
                );
                assert!(grid.is_empty());
            }
        }
    }

    #[test]
    fn extra_items_do_not_match_a_recipe() {
        // Planks plus a stray stick is not the log->planks recipe.
        let grid = grid(&[(0, 0, ItemId::LOG), (1, 1, ItemId::STICK)]);
        assert_eq!(craft(&grid), None);
    }

    #[test]
    fn shaped_recipes_match_anywhere_in_the_grid() {
        // Two planks stacked at the bottom-right of the grid make sticks.
        let mut grid = CraftingGrid::new();
        grid.set(1, 2, Some(ItemStack::new(ItemId::PLANKS, 1)));
        grid.set(2, 2, Some(ItemStack::new(ItemId::PLANKS, 1)));
        assert_eq!(
            craft_and_consume(&mut grid),
            Some(ItemStack::new(ItemId::STICK, 4))
        );
        assert!(grid.is_empty());

        // A 2×2 recipe in the lower-right 2×2 of the grid.
        let mut grid = CraftingGrid::new();
        for (row, col) in [(1, 1), (1, 2), (2, 1), (2, 2)] {
            grid.set(row, col, Some(ItemStack::new(ItemId::PLANKS, 1)));
        }
        assert_eq!(
            craft_and_consume(&mut grid),
            Some(ItemStack::new(ItemId::CRAFTING_TABLE, 1))
        );
        assert!(grid.is_empty());
    }

    #[test]
    fn shaped_recipes_accept_the_mirror_image() {
        // Iron axe, normal orientation.
        let normal = grid(&[
            (0, 0, ItemId::IRON_INGOT),
            (0, 1, ItemId::IRON_INGOT),
            (1, 0, ItemId::IRON_INGOT),
            (1, 1, ItemId::STICK),
            (2, 1, ItemId::STICK),
        ]);
        assert_eq!(craft(&normal), Some(ItemStack::new(ItemId::IRON_AXE, 1)));

        // Reflected left-to-right, which 1.8's checkMatch also accepts.
        let mirrored = grid(&[
            (0, 0, ItemId::IRON_INGOT),
            (0, 1, ItemId::IRON_INGOT),
            (1, 0, ItemId::STICK),
            (1, 1, ItemId::IRON_INGOT),
            (2, 0, ItemId::STICK),
        ]);
        assert_eq!(craft(&mirrored), Some(ItemStack::new(ItemId::IRON_AXE, 1)));
    }

    #[test]
    fn pickaxe_recipe_needs_the_three_by_three_layout() {
        let good = grid(&[
            (0, 0, ItemId::COBBLESTONE),
            (0, 1, ItemId::COBBLESTONE),
            (0, 2, ItemId::COBBLESTONE),
            (1, 1, ItemId::STICK),
            (2, 1, ItemId::STICK),
        ]);
        assert_eq!(craft(&good), Some(ItemStack::new(ItemId::STONE_PICKAXE, 1)));

        // Materials in the wrong row do not make a pickaxe.
        let bad = grid(&[
            (1, 0, ItemId::COBBLESTONE),
            (1, 1, ItemId::COBBLESTONE),
            (1, 2, ItemId::COBBLESTONE),
            (0, 1, ItemId::STICK),
            (2, 1, ItemId::STICK),
        ]);
        assert_eq!(craft(&bad), None);
    }

    #[test]
    fn shapeless_recipes_ignore_order() {
        let one = grid(&[
            (0, 0, ItemId::PAPER),
            (0, 2, ItemId::PAPER),
            (2, 1, ItemId::PAPER),
            (1, 0, ItemId::LEATHER),
        ]);
        let other = grid(&[
            (2, 2, ItemId::LEATHER),
            (1, 1, ItemId::PAPER),
            (0, 1, ItemId::PAPER),
            (2, 0, ItemId::PAPER),
        ]);
        assert_eq!(craft(&one), Some(ItemStack::new(ItemId::BOOK, 1)));
        assert_eq!(craft(&other), Some(ItemStack::new(ItemId::BOOK, 1)));
    }

    #[test]
    fn shapeless_recipes_need_the_exact_multiset() {
        // Three paper but no leather.
        let missing = grid(&[
            (0, 0, ItemId::PAPER),
            (0, 1, ItemId::PAPER),
            (0, 2, ItemId::PAPER),
        ]);
        assert_eq!(craft(&missing), None);
        // Four paper and one leather: one paper too many.
        let extra = grid(&[
            (0, 0, ItemId::PAPER),
            (0, 1, ItemId::PAPER),
            (0, 2, ItemId::PAPER),
            (1, 0, ItemId::PAPER),
            (1, 1, ItemId::LEATHER),
        ]);
        assert_eq!(craft(&extra), None);
    }

    #[test]
    fn crafting_consumes_one_per_cell_and_keeps_the_remainder() {
        let mut grid = CraftingGrid::new();
        grid.set(0, 0, Some(ItemStack::new(ItemId::PLANKS, 3)));
        grid.set(1, 0, Some(ItemStack::new(ItemId::PLANKS, 2)));
        assert_eq!(
            craft_and_consume(&mut grid),
            Some(ItemStack::new(ItemId::STICK, 4))
        );
        assert_eq!(grid.get(0, 0).map(ItemStack::count), Some(2));
        assert_eq!(grid.get(1, 0).map(ItemStack::count), Some(1));
    }

    #[test]
    fn iron_block_and_ingots_convert_both_ways() {
        let mut block = CraftingGrid::new();
        for row in 0..3 {
            for col in 0..3 {
                block.set(row, col, Some(ItemStack::new(ItemId::IRON_INGOT, 1)));
            }
        }
        assert_eq!(
            craft_and_consume(&mut block),
            Some(ItemStack::new(ItemId::IRON_BLOCK, 1))
        );
        assert!(block.is_empty());

        let mut ingots = grid(&[(1, 1, ItemId::IRON_BLOCK)]);
        assert_eq!(
            craft_and_consume(&mut ingots),
            Some(ItemStack::new(ItemId::IRON_INGOT, 9))
        );
        assert!(ingots.is_empty());
    }

    #[test]
    fn torch_recipe_accepts_wildcard_metadata() {
        // Charcoal is coal with metadata 1; the ingredient matches any metadata.
        let mut grid = CraftingGrid::new();
        grid.set(0, 0, Some(ItemStack::with_meta(ItemId::COAL, 1, 1)));
        grid.set(1, 0, Some(ItemStack::new(ItemId::STICK, 1)));
        assert_eq!(craft(&grid), Some(ItemStack::new(ItemId::TORCH, 4)));
    }

    #[test]
    fn ingredient_metadata_can_be_specific() {
        let any = Ingredient::new(ItemId::COAL);
        let charcoal = Ingredient::with_meta(ItemId::COAL, 1);
        let coal = ItemStack::new(ItemId::COAL, 1);
        let charcoal_stack = ItemStack::with_meta(ItemId::COAL, 1, 1);
        assert!(any.matches(&coal));
        assert!(any.matches(&charcoal_stack));
        assert!(!charcoal.matches(&coal));
        assert!(charcoal.matches(&charcoal_stack));
    }

    #[test]
    fn bread_and_bricks_and_bookshelf_recipes() {
        assert_eq!(
            result_item(&[
                (0, 0, ItemId::WHEAT),
                (0, 1, ItemId::WHEAT),
                (0, 2, ItemId::WHEAT)
            ]),
            Some(ItemStack::new(ItemId::BREAD, 1))
        );
        assert_eq!(
            result_item(&[
                (0, 0, ItemId::BRICK),
                (0, 1, ItemId::BRICK),
                (1, 0, ItemId::BRICK),
                (1, 1, ItemId::BRICK),
            ]),
            Some(ItemStack::new(ItemId::BRICKS, 1))
        );
        assert_eq!(
            result_item(&[
                (0, 0, ItemId::PLANKS),
                (0, 1, ItemId::PLANKS),
                (0, 2, ItemId::PLANKS),
                (1, 0, ItemId::BOOK),
                (1, 1, ItemId::BOOK),
                (1, 2, ItemId::BOOK),
                (2, 0, ItemId::PLANKS),
                (2, 1, ItemId::PLANKS),
                (2, 2, ItemId::PLANKS),
            ]),
            Some(ItemStack::new(ItemId::BOOKSHELF, 1))
        );
    }

    #[test]
    fn two_by_two_crafts_only_recipes_that_fit_the_inventory_square() {
        let mut table = CraftingGrid::new();
        for (row, col) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            table.set(row, col, Some(ItemStack::new(ItemId::PLANKS, 1)));
        }
        assert_eq!(
            craft_within(&table, 2),
            Some(ItemStack::new(ItemId::CRAFTING_TABLE, 1))
        );
        assert_eq!(
            craft_and_consume_within(&mut table, 2),
            Some(ItemStack::new(ItemId::CRAFTING_TABLE, 1))
        );
        assert!(table.is_empty());

        let mut log = CraftingGrid::new();
        log.set(1, 1, Some(ItemStack::new(ItemId::LOG, 1)));
        assert_eq!(
            craft_and_consume_within(&mut log, 2),
            Some(ItemStack::new(ItemId::PLANKS, 4))
        );
    }

    #[test]
    fn a_three_by_three_recipe_does_not_craft_in_the_two_by_two_square() {
        let mut pick = CraftingGrid::new();
        pick.set(0, 0, Some(ItemStack::new(ItemId::COBBLESTONE, 1)));
        pick.set(0, 1, Some(ItemStack::new(ItemId::COBBLESTONE, 1)));
        pick.set(0, 2, Some(ItemStack::new(ItemId::COBBLESTONE, 1)));
        pick.set(1, 1, Some(ItemStack::new(ItemId::STICK, 1)));
        pick.set(2, 1, Some(ItemStack::new(ItemId::STICK, 1)));
        assert_eq!(craft_within(&pick, 2), None);
        assert_eq!(
            craft_within(&pick, 3),
            Some(ItemStack::new(ItemId::STONE_PICKAXE, 1))
        );
    }

    #[test]
    fn a_two_by_two_grid_rejects_items_outside_the_accessible_square() {
        let mut grid = CraftingGrid::new();
        grid.set(0, 0, Some(ItemStack::new(ItemId::PLANKS, 1)));
        grid.set(0, 1, Some(ItemStack::new(ItemId::PLANKS, 1)));
        grid.set(2, 2, Some(ItemStack::new(ItemId::STICK, 1)));
        assert_eq!(craft_within(&grid, 2), None);
    }

    #[test]
    fn shapeless_flint_and_steel_in_either_order() {
        for cells in [
            [(0, 0, ItemId::IRON_INGOT), (2, 2, ItemId::FLINT)],
            [(2, 2, ItemId::FLINT), (0, 0, ItemId::IRON_INGOT)],
        ] {
            assert_eq!(
                result_item(&cells),
                Some(ItemStack::new(ItemId::FLINT_AND_STEEL, 1))
            );
        }
    }
}
