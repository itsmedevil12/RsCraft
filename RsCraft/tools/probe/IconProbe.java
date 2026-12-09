// Reads the 1.8.9 client's own item-model registration.
//
// The interesting part is RenderItem's private registerItems(): it builds an
// ItemModelMesher mapping (item, metadata) -> ModelResourceLocation. Reflection
// is blocked here, so this probe lets vanilla run that code against a
// ModelManager subclass that hands back a recording IBakedModel instead of
// baking anything. Querying the mesher then tells us exactly which model
// vanilla would draw for an item and damage value, including the special
// ItemMeshDefinition cases (potions, spawn eggs, enchanted books, maps,
// banners) -- no name guessing.
//
// It also prints ItemStack.hasEffect (the enchantment glint) and
// Item.getColorFromItemStack for tint indices 0..3 (leather armour, spawn egg
// base/overlay, potion liquid).
//
// Compile and run from tools/probe/run_icon_probe.sh.

import java.util.ArrayList;
import java.util.List;

import net.minecraft.client.renderer.ItemModelMesher;
import net.minecraft.client.renderer.block.model.BakedQuad;
import net.minecraft.client.renderer.block.model.ItemCameraTransforms;
import net.minecraft.client.renderer.entity.RenderItem;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import net.minecraft.client.resources.model.IBakedModel;
import net.minecraft.client.resources.model.ModelManager;
import net.minecraft.client.resources.model.ModelResourceLocation;
import net.minecraft.entity.EntityList;
import net.minecraft.init.Bootstrap;
import net.minecraft.item.Item;
import net.minecraft.item.ItemPotion;
import net.minecraft.item.ItemStack;
import net.minecraft.potion.Potion;
import net.minecraft.util.EnumFacing;

public final class IconProbe {
    /** An IBakedModel that remembers the location it was baked from. */
    private static final class RecordingModel implements IBakedModel {
        final ModelResourceLocation location;

        RecordingModel(ModelResourceLocation location) {
            this.location = location;
        }

        public List<BakedQuad> func_177551_a(EnumFacing face) {
            return new ArrayList<BakedQuad>();
        }

        public List<BakedQuad> func_177550_a() {
            return new ArrayList<BakedQuad>();
        }

        public boolean func_177555_b() {
            return false;
        }

        public boolean func_177556_c() {
            return false;
        }

        public boolean func_177553_d() {
            return false;
        }

        public TextureAtlasSprite func_177554_e() {
            return null;
        }

        public ItemCameraTransforms func_177552_f() {
            return null;
        }
    }

    /** Records every ModelResourceLocation instead of baking it. */
    private static final class Recorder extends ModelManager {
        ModelResourceLocation last;

        Recorder() {
            super(null);
        }

        public IBakedModel func_174953_a(ModelResourceLocation location) {
            last = location;
            return new RecordingModel(location);
        }

        public IBakedModel func_174951_a() {
            return null;
        }
    }

    private static String locationOf(IBakedModel model) {
        if (model instanceof RecordingModel) {
            return ((RecordingModel) model).location.toString();
        }
        return "?";
    }

    public static void main(String[] args) {
        Bootstrap.func_151354_b();
        EntityList.func_151514_a();
        Recorder recorder = new Recorder();
        RenderItem renderer = new RenderItem(null, recorder);
        ItemModelMesher mesher = renderer.func_175037_a();

        System.out.println("#icons\tid\tmeta\tmodel\tglint\ttint0\ttint1\ttint2\ttint3");
        for (Item item : Item.field_150901_e) {
            int id = Item.func_150891_b(item);
            List<Integer> damages = new ArrayList<Integer>();
            if (item instanceof ItemPotion) {
                for (int potion = 0; potion < Potion.field_76425_a.length; potion++) {
                    if (Potion.field_76425_a[potion] != null) {
                        damages.add(potion);
                        damages.add(potion | 0x4000);
                    }
                }
            } else if (id == 383) {
                // spawn egg: damage is the entity id
                for (int meta = 0; meta <= 120; meta++) {
                    damages.add(meta);
                }
            } else {
                for (int meta = 0; meta <= 15; meta++) {
                    damages.add(meta);
                }
            }

            for (int damage : damages) {
                ItemStack stack = new ItemStack(item, 1, damage);
                try {
                    IBakedModel model = mesher.func_178089_a(stack);
                    int t0 = tint(item, stack, 0);
                    int t1 = tint(item, stack, 1);
                    int t2 = tint(item, stack, 2);
                    int t3 = tint(item, stack, 3);
                    System.out.println(join("#icons", id, damage, locationOf(model),
                            stack.func_77962_s() ? 1 : 0, t0, t1, t2, t3));
                } catch (Throwable error) {
                    // Some damage values are not valid states for the item
                    // (leaves2 only has acacia/dark_oak, for example).
                }
            }
        }
    }

    private static int tint(Item item, ItemStack stack, int index) {
        try {
            return item.func_82790_a(stack, index);
        } catch (Throwable error) {
            return -1;
        }
    }

    private static String join(Object... parts) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < parts.length; i++) {
            if (i > 0) {
                sb.append('\t');
            }
            sb.append(parts[i]);
        }
        return sb.toString();
    }

    private IconProbe() {
    }
}
