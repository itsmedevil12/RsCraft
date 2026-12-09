// Dumps the parts of 1.8.9's block/item registry that a data table needs.
//
// This is our own probe code. It is compiled against the SRG-remapped 1.8.9 jar
// that lives (gitignored) under crates/rscraft-worldgen/.local/mc189/. Nothing
// from the jar is copied into the repository except the numeric facts printed
// here, which the generator turns into Rust tables.
//
// Usage (from RsCraft/crates/rscraft-worldgen/.local/mc189):
//   javac -cp srg.jar -d ../../../../tools/probe/build ../../../../tools/probe/BlockItemProbe.java
//   java -cp "srg.jar:../../../../tools/probe/build" BlockItemProbe > ../../../../tools/data/mc189.tsv
//
// Or just run tools/probe/run_probe.sh from the repo root.

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

import net.minecraft.block.Block;
import net.minecraft.block.state.IBlockState;
import net.minecraft.init.Bootstrap;
import net.minecraft.item.Item;
import net.minecraft.item.ItemArmor;
import net.minecraft.item.ItemFood;
import net.minecraft.item.ItemStack;
import net.minecraft.item.ItemSword;
import net.minecraft.item.ItemTool;
import net.minecraft.item.ItemAxe;
import net.minecraft.item.ItemHoe;
import net.minecraft.item.ItemPickaxe;
import net.minecraft.item.ItemSpade;
import net.minecraft.item.crafting.CraftingManager;
import net.minecraft.item.crafting.FurnaceRecipes;
import net.minecraft.item.crafting.IRecipe;
import net.minecraft.tileentity.TileEntityFurnace;
import net.minecraft.util.ResourceLocation;

public final class BlockItemProbe {
    @SuppressWarnings({"rawtypes", "unchecked"})
    private static String reg(Object registry, Object value) {
        try {
            Object key = ((net.minecraft.util.RegistryNamespaced) registry).func_177774_c(value);
            return key == null ? "?" : key.toString();
        } catch (RuntimeException e) {
            return "?";
        }
    }

    private static String esc(String s) {
        return s == null ? "" : s.replace('\t', ' ').replace('\n', ' ');
    }

    private static String kindOf(Item item) {
        if (item instanceof ItemPickaxe) return "pickaxe";
        if (item instanceof ItemAxe) return "axe";
        if (item instanceof ItemSpade) return "shovel";
        if (item instanceof ItemHoe) return "hoe";
        if (item instanceof ItemSword) return "sword";
        return "-";
    }

    /** One harvest-capable tool, flattened. */
    private static final class ToolRow {
        final String kind;
        final int level;
        final Item item;
        final ItemStack stack;

        ToolRow(String kind, int level, Item item) {
            this.kind = kind;
            this.level = level;
            this.item = item;
            this.stack = new ItemStack(item);
        }
    }

    public static void main(String[] args) {
        Bootstrap.func_151354_b();

        List<ToolRow> tools = new ArrayList<ToolRow>();
        for (Item item : Item.field_150901_e) {
            if (item instanceof ItemSword) {
                int damage = item.func_77612_l();
                int level = damage >= 1561 ? 3 : damage >= 250 ? 2 : damage >= 131 ? 1 : 0;
                tools.add(new ToolRow("sword", level, item));
            } else if (item instanceof ItemTool) {
                ItemTool tool = (ItemTool) item;
                tools.add(new ToolRow(kindOf(item),
                        tool.func_150913_i().func_77996_d(), item));
            }
        }

        // --- blocks -----------------------------------------------------
        System.out.println(
                "#blocks\tid\tregistry\tdisplay\titem_id\titem_name\tstack\tmax_damage\t"
                        + "max_meta\tsubtypes\thardness\tresistance\tlight\topacity\t"
                        + "harvest_tool\tharvest_level\tfull_cube\topaque\tmaterial");
        for (Block block : Block.field_149771_c) {
            int id = Block.func_149682_b(block);
            String registry = reg(Block.field_149771_c, block);
            String display = esc(block.func_149732_F());
            Item item = Item.func_150898_a(block);
            int itemId = -1;
            String itemName = "-";
            int stack = 0;
            int maxDamage = 0;
            if (item != null) {
                itemId = Item.func_150891_b(item);
                itemName = reg(Item.field_150901_e, item);
                stack = item.func_77639_j();
                maxDamage = item.func_77612_l();
            }

            int maxMeta = 0;
            int subtypes = 0;
            try {
                List<IBlockState> states = block.func_176194_O().func_177619_a();
                subtypes = states.size();
                for (IBlockState state : states) {
                    maxMeta = Math.max(maxMeta, block.func_176201_c(state));
                }
            } catch (RuntimeException e) {
                // A block without a state container: one implicit state.
                subtypes = 1;
            }

            float hardness = block.func_176195_g(null, null);
            float resistance = block.func_149638_a(null);
            String bestKind = "-";
            int bestLevel = -1;
            double bestSpeed = 1.0;
            for (ToolRow tool : tools) {
                float speed = tool.item.func_150893_a(tool.stack, block);
                if (speed > bestSpeed) {
                    bestSpeed = speed;
                    bestKind = tool.kind;
                }
            }
            if (!bestKind.equals("-")) {
                // The lowest tier of the fast tool that yields a drop; blocks a
                // hand can already harvest impose no tier requirement.
                int level = 99;
                for (ToolRow tool : tools) {
                    if (tool.kind.equals(bestKind) && tool.item.func_150897_b(block)) {
                        level = Math.min(level, tool.level);
                    }
                }
                bestLevel = level == 99 ? 0 : level;
            }

            System.out.println(join("#blocks",
                    id, registry, display, itemId, itemName, stack, maxDamage,
                    maxMeta, subtypes, hardness, resistance,
                    block.func_149750_m(), block.func_149717_k(),
                    bestKind, bestLevel,
                    block.func_149662_c() ? 1 : 0,
                    block.func_149686_d() ? 1 : 0,
                    block.func_149688_o().getClass().getSimpleName().replace("Material", "")));
        }

        // --- items ------------------------------------------------------
        System.out.println(
                "#items\tid\tregistry\tdisplay\tstack\tmax_damage\tmax_meta\t"
                        + "subtypes\thas_subtypes\ttool_kind\ttool_level\t"
                        + "armor_slot\tarmor_points\tfood\thunger\tsaturation\twolf_food");
        for (Item item : Item.field_150901_e) {
            int id = Item.func_150891_b(item);
            ItemStack stack = new ItemStack(item);
            int maxMeta = 0;
            int subtypes = 0;
            if (item instanceof net.minecraft.item.ItemBlock) {
                Block block = ((net.minecraft.item.ItemBlock) item).func_179223_d();
                try {
                    List<IBlockState> states = block.func_176194_O().func_177619_a();
                    subtypes = states.size();
                    for (IBlockState state : states) {
                        maxMeta = Math.max(maxMeta, block.func_176201_c(state));
                    }
                } catch (RuntimeException e) {
                    subtypes = 1;
                }
            }
            String toolKind = "-";
            int toolLevel = -1;
            if (item instanceof ItemTool) {
                ItemTool tool = (ItemTool) item;
                toolKind = kindOf(item);
                toolLevel = tool.func_150913_i().func_77996_d();
            } else if (item instanceof ItemSword) {
                toolKind = "sword";
                int damage = item.func_77612_l();
                toolLevel = damage >= 1561 ? 3 : damage >= 250 ? 2 : damage >= 131 ? 1 : 0;
            }
            String armorSlot = "-";
            int armorPoints = 0;
            if (item instanceof ItemArmor) {
                ItemArmor armor = (ItemArmor) item;
                armorSlot = new String[] {"helmet", "chestplate", "leggings", "boots"}[armor.field_77881_a];
                armorPoints = armor.field_77879_b;
            }
            int food = 0;
            int hunger = 0;
            float saturation = 0.0f;
            int wolf = 0;
            if (item instanceof ItemFood) {
                ItemFood f = (ItemFood) item;
                food = 1;
                hunger = f.func_150905_g(stack);
                saturation = f.func_150906_h(stack);
                wolf = f.func_77845_h() ? 1 : 0;
            }
            System.out.println(join("#items",
                    id, reg(Item.field_150901_e, item), esc(item.func_77653_i(stack)),
                    item.func_77639_j(), item.func_77612_l(), maxMeta, subtypes,
                    item.func_77614_k() ? 1 : 0, toolKind, toolLevel,
                    armorSlot, armorPoints, food, hunger, saturation, wolf));
        }

        // --- smelting ---------------------------------------------------
        System.out.println("#smelting\tinput_id\tinput_meta\toutput_id\toutput_meta\tcount\txp");
        FurnaceRecipes furnace = FurnaceRecipes.func_77602_a();
        Map<ItemStack, ItemStack> smelting = furnace.func_77599_b();
        for (Map.Entry<ItemStack, ItemStack> e : smelting.entrySet()) {
            ItemStack in = e.getKey();
            ItemStack out = e.getValue();
            System.out.println(join("#smelting",
                    Item.func_150891_b(in.func_77973_b()), in.func_77960_j(),
                    Item.func_150891_b(out.func_77973_b()), out.func_77960_j(),
                    out.field_77994_a, furnace.func_151398_b(in)));
        }

        // --- fuel -------------------------------------------------------
        System.out.println("#fuel\tid\tmeta\tburn_ticks");
        for (Item item : Item.field_150901_e) {
            int id = Item.func_150891_b(item);
            for (int meta = 0; meta <= 15; meta++) {
                ItemStack stack = new ItemStack(item, 1, meta);
                int burn = TileEntityFurnace.func_145952_a(stack);
                if (burn > 0) {
                    System.out.println(join("#fuel", id, meta, burn));
                }
            }
        }

        // --- recipe outputs ---------------------------------------------
        // Ingredients are private in 1.8.9's IRecipe implementations, so this
        // is what vanilla exposes: every recipe's output, size and class.
        System.out.println("#recipes\tindex\toutput_id\toutput_meta\tcount\twidth\theight\tclass");
        int index = 0;
        for (IRecipe recipe : CraftingManager.func_77594_a().func_77592_b()) {
            ItemStack out = recipe.func_77571_b();
            if (out == null) {
                continue;
            }
            int size = recipe.func_77570_a();
            System.out.println(join("#recipes", index++,
                    Item.func_150891_b(out.func_77973_b()), out.func_77960_j(),
                    out.field_77994_a,
                    size == 0 ? -1 : size,
                    size == 0 ? -1 : size,
                    recipe.getClass().getSimpleName()));
        }
    }

    private static String join(Object... parts) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < parts.length; i++) {
            if (i > 0) {
                sb.append('\t');
            }
            Object p = parts[i];
            if (p instanceof Float) {
                sb.append(String.format(java.util.Locale.ROOT, "%.4f", p));
            } else {
                sb.append(p);
            }
        }
        return sb.toString();
    }

    private BlockItemProbe() {
    }
}
