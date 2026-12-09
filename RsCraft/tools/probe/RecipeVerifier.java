// Verifies a generated recipe list against 1.8.9's own CraftingManager.
//
// Input: a TSV where each line is nine grid cells (`id:meta` or `-`) followed
// by the expected result `id:meta:count`. The probe fills a 3x3
// InventoryCrafting exactly as written and asks the vanilla manager what it
// crafts. It prints one line per recipe: `OK` or `MISMATCH <expected> <got>`.
//
// Ingredient lists in 1.8.9's IRecipe implementations are private, so this is
// how the generated table is checked against the jar: the grid is built from
// our data, and vanilla chooses the output.

import java.io.BufferedReader;
import java.io.FileReader;
import java.io.IOException;

import net.minecraft.init.Bootstrap;
import net.minecraft.inventory.Container;
import net.minecraft.inventory.InventoryCrafting;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.item.crafting.CraftingManager;

public final class RecipeVerifier {
    public static void main(String[] args) throws IOException {
        Bootstrap.func_151354_b();
        Container container = new Container() {
            public boolean func_75145_c(net.minecraft.entity.player.EntityPlayer player) {
                return true;
            }
        };
        int ok = 0;
        int bad = 0;
        int total = 0;
        try (BufferedReader reader = new BufferedReader(new FileReader(args[0]))) {
            String line;
            while ((line = reader.readLine()) != null) {
                if (line.isEmpty()) {
                    continue;
                }
                String[] fields = line.split("\t", -1);
                if (fields.length != 10) {
                    throw new IllegalArgumentException("wanted 10 columns: " + line);
                }
                InventoryCrafting grid = new InventoryCrafting(container, 3, 3);
                for (int i = 0; i < 9; i++) {
                    if (!fields[i].equals("-")) {
                        String[] parts = fields[i].split(":");
                        int id = Integer.parseInt(parts[0]);
                        int meta = Integer.parseInt(parts[1]);
                        grid.func_70299_a(i, new ItemStack(Item.func_150899_d(id), 1, meta));
                    }
                }
                String want = fields[9];
                total++;
                String actual;
                try {
                    ItemStack got = CraftingManager.func_77594_a().func_82787_a(grid, null);
                    actual = got == null ? "-" : Item.func_150891_b(got.func_77973_b())
                            + ":" + got.func_77960_j() + ":" + got.field_77994_a;
                } catch (Throwable t) {
                    actual = "ERROR";
                }
                if (want.equals(actual)) {
                    ok++;
                } else {
                    bad++;
                }
                System.out.println("ROW\t" + line + "\t" + actual);
            }
        }
        System.out.println("TOTAL\t" + total + "\tOK\t" + ok + "\tBAD\t" + bad);
    }

    private RecipeVerifier() {
    }
}
